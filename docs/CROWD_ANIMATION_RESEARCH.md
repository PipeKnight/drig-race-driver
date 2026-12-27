# Crowd animation resources and packet evaluation

Crowd animation is researched at the resource, local timer and ordinary packet-dispatch level; the ordinary playable renderer still omits the crowd subsystem and cloth. A default-off bounded Detroit USA static billboard preview is under validation; faithful animated poses are not yet verified.

Recorded 23 October 2026. Independently authored findings; no original pseudocode, asset payloads, matrices, key samples, textures or captures are included. Detailed purchased-data checks remain in ignored private evidence.

## Current port and related work

The static object path in `crates/grid-app/src/main.rs::append_objects` loads rigid mesh sources, saved placements and diffuse bindings. `append_entities` selects startup renderables but reports omitted cloth components. `grid-formats/src/mesh.rs::read_static_meshes` explicitly excludes skinnable sources. The supported single-float rigid SkinIndices stream is not weighted crowd skinning.

See [object placements](ORNAMENT_PLACEMENTS.md), [entity components](ENTITY_COMPONENTS.md) and [PSSG payloads](PSSG_PAYLOADS.md) for the existing loader boundaries. [Audio research](AUDIO_RESEARCH.md) §7.5 already covers crowd sound/excitement: its nearby-voice budget is not a visual crowd draw limit. The owner's graphics request is tracked in [the roadmap](GRAPHICS_ROADMAP_RU.md).

## Resource graph

Donington's organism dataset explicitly selects `crowd_anims.pssg`, the European billboard package, the dedicated camera-flash package and the male/female/marshall character variants. Its maleVariant0 is `cr_male_2.pssg`, not the similarly named `cr_male.pssg`.

The shared organism dataset separately names the route crowd placement binary, binary XML crowd definitions, high-level animation selection, prop definitions and hand-held cloth templates. Existing bounded binary XML decoding reads the definitions; names alone do not establish scheduler behaviour or placement-binary strides.

Crowd definitions distinguish standing/sitting, skinned geometry/billboards, platform batches, animation selectors, camera eligibility and source LOD settings. The bank contains named idle, clap, excitement and reaction clips. Standing crowd placement framing now has independent CPU controls described below; moving paths remain opaque. Preserve the source positions rather than scattering people at invented positions.

## Ordinary packet structure: bounded payload reader

`grid-formats/src/pssg.rs::read_tree` currently rejects the unsupported packet payload because it is outside the explicit raw-leaf policy. The private probe adds only explicit packet-data names in its own process; no general unknown-node fallback or production parser change was made.

Observed ordinary L4/S4 serialization is big endian:

1. Channel count and declared alignment.
2. Per channel: length-prefixed target and semantic strings, key count, two aligned-layout offsets.
3. Per key: time followed by four float32 values.

The saved offsets describe a separately sized aligned packet layout, not offsets into the variable-length serialized payload. Bounds checks include exact payload consumption, valid counts/names/semantics, finite keys, ordered times, no native-span overlap/escape and agreement with parent size/alignment. Raw serialized float values must be preserved independently of later quaternion conventions.

Private validation decoded 282 ordinary packets across the crowd and front-end animation banks with exact byte roundtrip and no failures. Eighty-five truncated prefixes of a real minimal packet and15synthetic corruptions reject. Clip reference counts and resolution were also checked across four packet-containing banks. Driver/cockpit KA variants and B1 remain unsupported; B1 must not be assumed to mean a Boolean event. A bank may contain unsupported packets and a clip may reference them. Future integration must preserve known opaque envelopes and reject unsupported clips explicitly; silently skipping a referenced packet is not complete clip support.

This proves the selected resource structure, not pose evaluation or rendered compatibility. G263 adds a bounded public ordinary-payload reader, described below; purchased-file fixtures remain private. Bank-level PSSG admission and active clip support remain separate.

## Thirty animation targets and twenty-three weighted joints

The apparent mismatch is resolved by the full source transform hierarchy. All 30 crowd rotation target names match exactly in each of the three selected Donington rigs: 23 JOINTNODEs and 7 ordinary NODEs. Ordinary neck/finger transform nodes are not missing bones. Two further helper NODEs provide named prop pivots.

The ordinary neck NODE is on the weighted head's parent chain. Do not discard ordinary NODEs, zip animation channels with the 23 weighted palette, or truncate seven channels. Maintain a full named transform graph and a separate SKINJOINT-resolved weighted palette.

Raw source bind checks follow the explicit skeleton and joint references. Inverse-bind/source-world products cancel within approximately 3.2e-7 across the selected rigs. Each inverse in the male control uniquely matches its named joint world; rotating the palette by one entry fails clearly. All 1932 male source vertices across five mesh sources retain their bind coordinates within approximately 3.2e-7 under the independently reconstructed weighted bind transform. This is a numerical CPU control over saved float32 inputs, not GPU/native bit parity.

Stored geometry instances share the rig/palette. Source LOD configuration and the number of stored instances differ; actual runtime selection/crossfade must still be traced. Name matching does not establish that every stored mesh should render together.

## Concrete evaluator provenance [D]

The shared master/cache was reused for exactly three targeted read-only decompilations, with lookups first and normal lock handling. No new Ghidra project, broad decompile pass or original executable execution was needed.

| Address | Independently derived role |
|---|---|
| 0x00C7D700 | Ordinary S4 registration initializer, identified by exact type/factory arguments |
| 0x00B33190 | S4 factory, installs vtable 0x00D3E3F0 |
| 0x00D3E3F0 | S4 vtable; slot +0x34 selects 0x00B32B80 |
| 0x00B32B80 | Ordinary S4 bound-slot evaluator |
| 0x00C7D7C0 | Ordinary L4 registration initializer |
| 0x00B34C80 | L4 factory, installs vtable 0x00D3E520 |
| 0x00D3E520 | L4 vtable; slot +0x34 selects 0x00B34770 |
| 0x00B34770 | Ordinary L4 bound-slot evaluator |
| 0x00B2DA90 | Shared adjacent-key search and clamped fraction |
| 0x00CB15FC | Float32 spherical/linear threshold, approximately .999 |
| 0x00AC7080 | Called for a per-channel binding map; internals not traced |
| 0x00D39A74 | NeAnimTimer type-name navigation target |
| 0x00C7C763 | Candidate reference instruction for that timer type; not an evaluator entry |

Factory assignments and vtable entries connect the exact classes to these evaluators; registration string references alone would not have been sufficient. Cached pseudocode remains private in the main checkout's `local/re-cache/00B32B80.c`, `00B2DA90.c` and `00B34770.c`. No original function execution parity is claimed. [Shared RE workflow](re/README.md) describes reuse and address lookup.

## Recovered interpolation [D]

Both ordinary evaluators traverse the resolved channel map, skip negative output indices and write four values plus weight 1 to bound slots. These slots are distinct from the weighted skin palette. One-key channels copy saved values directly.

The shared helper brackets adjacent float timestamps and clamps the interval fraction to 0..1. Exact interior keys choose the previous interval with fraction 1. There is no looping, quantization or clock conversion at this layer.

L4 uses four-component linear interpolation. S4 computes the raw quaternion dot: below the float32 threshold near .999 it uses spherical sine weights; otherwise it uses **unnormalized component linear interpolation**. This function does not normalize inputs/output, apply abs(dot), flip quaternion signs or clamp dot before the inverse cosine. A generic normalized shortest-path library interpolation is therefore not automatically equivalent.

The inverse-cosine and sine identities were reused from existing [joint](JOINTS_RESEARCH.md) and [audio control](ENGINE_AUDIO_CONTROL.md) research rather than inferred from convenient names. The private source-guided math model exercises the near-linear and negative-dot differences; it is not an unchanged-native execution or CRT bit-parity test.

## Pose conventions and remaining uncertainty

Multiple named-rig constant-channel comparisons strongly support XYZW converted to the existing row-vector basis and absolute-like local orientation values. Broad permutation controls support that choice beyond symmetric pelvis quaternions. Simple direct bind-delta multiplication fails those controls. Source hierarchy composition child*parent is independently supported by bind cancellation.

The packet evaluator writes raw interpolated slots without bind multiplication. A later layer can still retarget, blend, convert reference deltas or extract root motion. HLA's Delta label alone does not establish the arithmetic. Quaternion-to-local-matrix reconstruction and the complete pose consumer remain unverified; a faithfully animated skeleton is not claimed.

Time is still **bank time**. Most timestamps resemble an authoring frame grid, but some genuinely do not; retain source timestamps without snapping. The evaluator consumes the incoming scalar directly. Upstream seconds conversion, clip speed, phase and loop policy require the timer/slot consumer or a discriminating original pose observation. The timer type reference above is a bounded next navigation point, not evidence of seconds.

## Independent future work

- **People:** bounded route placement reader, original clock/selector rules, full named hierarchy and verified pose conversion, weighted skinning and source LOD transitions. Validate previous-frame poses in motion, shadows and reflections.
- **Stationary flags:** source entity pool references resolve to two real track cloth templates with topology/attachments and track wind parameters. Rendering currently omits the 24 selected Donington cloth components. Cloth placement binary and solver semantics remain open; an invented sine deformation is not restoration.
- **Hand-held flags:** a separate prop/helper/cloth path depends on real hand attachment. It must not block stationary track cloth. Some configured prop nodes are absent from the inspected prop package; do not synthesize missing meshes from their names.
- **Camera flashes:** a dedicated source quad/texture package and eligibility data exist. Trigger rate/duration, position, blend/depth state and illumination policy remain unresolved. Random screen twinkles or invented point lights do not establish source parity.

Private evidence is recorded in `local/handoff/crowd-animation-audit.md`, `crowd-neanim-l4.md`, `crowd-binding-audit.md`, `crowd-evaluation-audit.md`, `crowd-runtime-evaluation.md` and their private draft/probe directories. Those files include purchased-derived metadata and must remain ignored. This public summary intentionally contains no raw key, matrix, vertex or pseudocode dump.



## Standing placement reader and USA crowd continuation (private draft, 23 October 2026)

A new independent CPU probe resolves the standing crowd catalogue rather than scattering spectators at invented locations. It validates all 97 installed route placement files, accounting for 1,291,209 standing records. Each source position lies in its referenced cell bounds and spatial grid cell; the saved two-component orientation has unit length within the checked tolerance. Every selected standing payload reconstructs byte-for-byte. The same private probe rejects 161 truncated synthetic prefixes and 22 synthetic corruptions. These are format controls, not execution or rendered parity.

Observed framing is little endian with absolute offsets to grid metadata, occupied-cell descriptors and a group catalogue. A cell descriptor is 40 bytes; each group descriptor is 16 bytes; each standing record is 28 bytes, containing an orientation pair, XYZ position, an unknown scalar and occupied-cell reference. Moving groups are separately identified and their bounded payloads remain opaque. Exact group counts, per-cell standing/moving totals, contiguous payload ranges and the terminating name table are checked. The unknown scalar is not treated as animation time or RNG. Four valid Jarama boundary cases require care: float32 arithmetic can round across an authored cell edge. The proposed reader checks that relationship in float64 while preserving all original float32 values.

The private Rust placement reader is independently authored but remains uncompiled/unapplied until the integration owner runs the crate checks. Its synthetic tests and the Python controls are distinct evidence. A production consumer requiring complete moving paths must explicitly reject the opaque moving groups rather than silently claim complete placement support.

Detroit's dataset selects the USA billboard atlas and USA male/female rigs; it does not select the European resources used by the earlier Donington rig controls. Route 8 contains 6,854 saved static instances, of which 4,667 use the male/female grandstand sets. Their instance-set references resolve to the corresponding sitting stances and grandstand animation selectors. Those counts do not establish how many actors any runtime quality setting displays. Separate USA neutral-bind controls now resolve all 30 animation targets and 23 weighted joints; weighted source vertices remain at bind positions within 3.66e-7, and a deliberately rotated palette fails. This is bind-only CPU evidence, not animated orientation/time or GPU parity.

Two explicitly selected saved Shader Model 3 programs were disassembled through the existing installed Microsoft helper, without another Ghidra project. The ordinary billboard vertex program expands a horizontally camera-facing card from each origin using supplied width/height/corner data. It does not consume actor yaw at this stage. The fragment program combines the diffuse texture with a three-colour tint mask, retaining the uncovered mask remainder, then applies its lighting/fog terms. This establishes a narrow saved-variant shader contract; it does not establish palette selection, skin/billboard fade scheduling, clock or arm animation. The unswayed runtime corner table is established separately below.

A default-off, bounded static USA grandstand preview is prepared privately. It retains source positions, sex/group identity and opaque placement metadata; its palette choice is explicitly variant 0 / colour set 0, rather than a claimed recovered variation policy. The candidate remains a static diagnostic: an explicit fixed source-scale fixture, unswayed static corners, Bevy PBR lighting and Bevy A2C are adaptations, and nearby original skinned poses/animation are not reproduced. It must not be promoted as restored animated crowds before independent checks and matched original observations.

### Camera flash runtime material

One targeted shared-cache decompilation of setup function `0x00762370` establishes an important distinction: the flash asset's saved billboard material is replaced at runtime with the `camera_flash` shader group. The pinned shader pack's saved ordinary flash pass uses additive RGB source-alpha/one blending with depth testing/writing. This is a dedicated render effect; it is not evidence of an emitted point light. Setup is not the trigger scheduler. The subsequent targeted work below recovers event cadence and source actor selection; the static preview still fabricates neither flashes nor attachment transforms.

Private inputs, raw disassembly, exact program/asset hashes, structural reports, synthetic controls and unapplied integration drafts are under `local/handoff/drafts/stadium-crowd01/`, indexed by its `manifest.json`; the short handoff is `local/handoff/stadium-crowd.md`. The already pinned shader-pack SHA is `b6b29b80397d12def9c90f5afcff9ea8f335d07da3dc81e293273b468c9029a6`; selected billboard vertex/fragment bytecode hashes are `c621ae6e6c175ab07b21f61337fa44923843430dd1b4c024a1d5ce4279d36808` and `dde97f344b0e5fba010bc778fd2f639892ca05cd594769a7fe0b028c24b6a0e1`. These identify selected saved variants, not live original execution.


### Runtime billboard corner stream

Targeted shared-cache analysis of `0x00759280` identifies the stance table used by the bounded stream writer at `0x00751970`. The table supplies packed half-precision UV/corner pairs to four repeated compact actor descriptors. Its unswayed order is left-bottom, left-top, right-bottom, right-top, with a bottom-centre anchor and dimensions already included in the corner offsets. Horizontal atlas orientation follows the source table rather than an assumed generic quad. The saved four-vertex PSSG mesh has no UV stream and is not itself this generated corner stream.

The separate `0x0075DF70` render-list builder selects LOD/distance/budget lists; it is not the GPU corner writer. Bounded assembly of `0x00773400` shows an upper-corner update, but its clock and selection remain outside this static control. The corrected private preview uses the recovered unswayed layout; the full population variation sequence, animated skinned poses and lighting remain separately unverified. The subsequent scheduler contract does not establish live clock or rendered parity. Rustfmt parsing is not a compiled or rendered check.


### Compact actor descriptors and flash events



Source navigation separates each source actor from its compact render descriptor and expanded billboard vertices. The descriptor carries the origin, three packed tint colours, a packed width/height scale pair and opacity. Per-stance size variation is generated through the source random-scale helper. The private diagnostic now explicitly selects a fixed source-draw fixture; it does not reproduce the original global random sequence or population variety.

Targeted function0x00762710 recovers flash age/expiry, a metric-dependent emission interval, event sorting and GPU row generation. The caller supplies a signed scalar; its engine clock domain remains unverified. Default constructor constants and the separate source spawn/eligibility function are identified privately. This advances the scheduler contract but does not yet establish source flash placement/attachment, full selection, rendered geometry or live parity; the preview still emits no flashes.

### Source camera-flash placement

The source spawn helper0x007528A0 now establishes selection from source occupied cells and actors with hasCamera eligibility, bounded to300 candidates per selected cell. It uses original actor positions and orientation, a source local fallback point, and actual runtime attachment translations when available. Two possible attachment pointers exist; their node names are not yet identified and are not guessed.

Together with0x00762710 this supports a small private CPU behavior draft with caller-supplied source random outputs and signed scalar. It adds neither invented lights nor screen-space flashes. The scalar clock domain, actual full-engine random sequence, live attachment transforms and rendered GPU behavior remain separate checks. The new draft is unapplied and uncompiled; only rustfmt syntax parsing has run.

### Selected camera-flash shader consumer

Two selected saved camera-flash shader programs now close the vertex-scalar ambiguity: the vertex program uses XYZ for projection, forwards the fourth position component as opacity and preserves UVs. The fragment program samples the source flash texture, preserves its RGB and multiplies its alpha by that opacity. The saved ordinary pass then adds the result with source-alpha/one blending. This is an unlit texture effect rather than an emitted scene light. Runtime setup0x00762370 resolves the dedicated camera_flash group and texture binding, connecting the earlier CPU producer with this selected saved consumer. Actual live variant/overrides, colour-space handling, index winding and caller-axis/clock/attachment details remain unverified.

Selected VP SHA:f2399e34d331d9c3d83238afcdd532b6bd6f09337637ccd8bbd127681b54e920; FP SHA:202ea16028955f875ab99ecaf00010786446220f4325cd6c3f3c19f660c57690. Evidence remains private under local/handoff/drafts/stadium-crowd01/.

The ordinary flash job at `0x0076D4AA` passes its time step and camera
angle from offsets `+0x0C` and `+0x50`. The angle is read from camera
offset `+0xD0` through the plugin copy at `0x0063A0F6`. The projection
passes the same field to the half-angle calculation at
`0x0063A819–0x0063A84D`. Flash eligibility therefore uses the full
vertical field of view. Two original flash quads confirm that their
vertical axis follows the active camera. The normalized axis error
from that view is at most .000303. The shared flash path uses those
inputs on each active camera. Original event timing and the blend
domain have independent validation requirements.

The updater at `0x00762710` adds the absolute update delta to a binary32
accumulator. It derives the interval from the number of actors in the
current view's selected cells, with 0.5 seconds at 50 actors and 0.1
seconds at 1,000. With a selected cell list, it consumes one interval
for each attempt while the remainder is strictly above the interval.
The clock retains the remaining time even when a selected cell has no
eligible flash actor.

The forward renderer uses the race simulation delta and checkpoints the
remainder alongside its existing random state for Flashback. Instant
replay displays stored events at their playback times. Matching individual
original events still requires its global random state and animated
attachment points.

## Source stance sway accumulator (G259)

Bounded assembly identifies 0x007595B0 as the upper-corner sway phase updater. It adds saved swaySpeed times an incoming scalar to the phase, repeatedly subtracts 360 above 360 or adds 360 below zero, then calls the existing corner writer. Exactly 360 is retained. The incoming scalar is forwarded through the identified controller wrapper; its wall-clock origin is not established. This is independent of skeletal arm animation.

## Source animation timer continuation (G259, 24 October 2026)

One targeted shared-master decompile identifies the confirmed animation timer's absolute input setter/remapper at `0x00ACA930`. It retains requested input separately from mapped output and uses configured input extent, output span/offset and repeat count. The finite-count branch retains the final endpoint, with no general beyond-end clamp. Its integer conversion truncates toward zero; a generic nearest-rounded or normalized modulo implementation would not reproduce that contract.

Bounded assembly separately identifies `0x00ACAC50` as the delta accumulator with enable/stop flags. This distinguishes remapping from advancement, but establishes neither wall-clock seconds nor the actual crowd playback configuration. The upstream caller and mapped-output-to-pose consumer remain unverified. Source corner sway also has its own phase accumulator; it is independent of skeletal arm animation.

Private evidence: `local/handoff/drafts/stadium-crowd01/animation-timer-note-02.md`, `animation-timer-contract-02.json` and bounded ASM. The independently authored Python examples exercise arithmetic distinctions only; no native execution, animation integration or rendered parity is claimed.

## Crowd controller timer/evaluation connection

A targeted shared-master decompile of `0x0074F720` connects the selected controller timer to an evaluation entry. Both modes advance the same timer with the incoming scalar unchanged, then pass its mapped output to `0x00AC3D90`. One mode evaluates a primary pair; another evaluates two selected pairs at that same mapped time before combination. The result is forwarded to a virtual consumer. This establishes ordering and data flow, without identifying the pair's concrete clip/binding types or proving the downstream packet and local-pose consumer.

No wall-clock conversion is established here. The common evaluation entry is described below; the binding and local-pose consumer remain unverified. Private evidence and field distinctions are recorded in `local/handoff/drafts/stadium-crowd01/animation-evaluation-note-03.md`. No skeletal animation implementation or rendered parity is claimed.


## Timer to ordinary packet dispatch

One targeted shared-master decompile of `0x00AC3D90` closes the local timer-to-packet bridge. The selected controller's mapped timer output is passed unchanged through a packet traversal to virtual slot +0x34. Previously confirmed ordinary S4/L4 vtables resolve that slot to the recovered interpolation functions. The traversal clears output weights before dispatch, rather than clearing every stored float4 value; channels left at zero weight must not become valid pose data merely because old values remain in memory.

This connects the recovered local stages when the selected packet has the confirmed ordinary class. Actual crowd clip selection and clock units, full binding semantics, layer combination and the final bound-slot-to-local-pose consumer remain unresolved. No faithful arm animation or rendered parity is claimed. Private evidence is recorded in `local/handoff/drafts/stadium-crowd01/animation-packet-dispatch-note-04.md`.

## Bounded static USA preview (G260, two-view diagnostic)

The observed placement reader preserves standing XYZ, orientation pair, opaque scalar and cell, and leaves moving payloads opaque. An opt-in `--crowd-preview control|static-billboards` adapter selects Detroit route_8 male/female grandstand placements and USA dataset/atlas definitions. Off loads no crowd resources; Control validates source data without adding render assets or entities. Static rendering is bounded to baseline MSAA4, LOD0 reference, subroute0, output and benchmark1..600, with no driving/menu/headless/collision/PERF/compositor or simultaneous fence-coverage diagnostic.

The preview uses variant0/colourSet0 and an explicit source-draw5000 scale fixture; it does not replay global RNG, sway, arm motion, near skinned LOD or camera flashes. PBR curved normals, Bevy A2C and disabled crowd shadows are authored adaptations. Finite coordinates and output vertices are checked before appending each card. Rust synthetic/purchased tests and actual rendered Off/Control/Static comparisons must pass before claiming visible spectators; prior Python framing checks do not substitute for Rust execution.


The integrated Rust candidate passes seven app and five placement tests, including actual purchased controls, and package Clippy. A baseline release executable renders all three modes successfully in two fixed views without WGSL errors. The second view's Off/Control decoded pixels match exactly; the first has one green-channel quantization difference also observed between independent Off repeats. Each Control exactly matches an independent Off repeat, so the bounded neutrality admission records that variability instead of claiming deterministic within-pair equality. Original failed exact checks remain private evidence.

Root and an independent reviewer see recognizable correctly placed people, plausible scale and foreground occlusion without obvious opaque card rectangles or scrambled UVs. Repeated variant0 faces/shirts remain visible. The second angle is a previously recorded authored port camera, not an independently sampled original viewpoint. This establishes a static diagnostic only; actual source animation, nearby skinned actors, variation, flashes, lighting parity and runtime quality/performance remain open. Final integration checks are separate from these frozen-executable captures.


After integration of fresh main F565–F567, the full required gate passes 957 tests, workspace Clippy, four unchanged simulation identities and 24 quick-soak scenarios. A fresh baseline executable completes all six two-view GPU runs without shader errors. The static images are decoded-pixel identical to the preceding executable in both views. The second Off/Control pair remains exactly equal; the primary retains the same documented one-pixel Off-repeat variability. These are bounded static rendering checks, not animation or source radiometric parity. Full provenance and the original failed strict comparisons remain private in `local/graphics/crowd-preview01/post-main/`.


## Bounded ordinary payload reader (G263, 24 October 2026)

`grid-formats/src/anim_packet.rs` reads an explicitly bounded ordinary L4 or S4 leaf with exact parent/leaf/native-layout metadata. It preserves target order and every finite float32 key bit, including signed zero; it does not normalize quaternions, infer seconds, snap keys, interpolate, build poses or add a PSSG-wide leaf fallback. KA/B1 and mismatched families fail explicitly.

Before allocation, the reader checks count/byte limits and complete serialized key spans. It validates native array alignment, header exclusion, disjoint ranges, exact aligned tail, finite nonnegative nondecreasing timestamps and complete payload consumption. Equal timestamps remain resource data with no playback policy inferred. Seven synthetic Rust tests cover roundtrip/signed zero, every synthetic truncated prefix, unsupported families, counts/names/layout, nonfinite/decreasing keys, native tail and cross-channel overlap.

The independently authored private core compiles under pinned Rust1.99.0 and passes all seven tests. A separate serial Rust harness agrees with the checked Python decoder for 282 purchased ordinary payloads: 5,935 channels, 406,808 keys and 2,034,040 float32 words, every target/semantic/native offset, and 282 exact byte reencodes. Eighty-five real truncated prefixes and 15 reconstructed exact prior malformed cases reject. Stronger native alignment/header checks pass the same corpus. Original banks are read in place with hashes checked before/after; no purchased raw fixture or pseudocode is public.

The public integration adds API documentation, an exported Result alias and Display/std::error::Error. Preliminary Clippy rejected two fixed-width chunks_exact loops; the correction uses typed as_chunks for the already exact 20-byte key and 4-byte word spans. The original failure is retained. A fresh harness importing the actual corrected public module repeats all 282 purchased field/bit comparisons and exact reencodes, plus 85 real prefixes and 15 malformed controls, successfully. The required full gate passes 964 workspace tests, workspace Clippy, four unchanged simulation identities and 24 quick-soak scenarios. The production PSSG bank reader and skeletal animation consumer are unchanged. Private provenance is in `local/handoff/drafts/stadium-crowd01/packet-rust-next/public-purchased-run02/`, its `public-verification-results.md`, and `local/graphics/skid-whitening01/prepush/summary.md`. This is resource-format verification, not faithful arm motion or runtime source parity.


## Exact animation-data tree admission (G269)

The PSSG tree reader now treats only the observed ordinary L4/S4 and opaque B1/L4_KA data leaves as raw data, requiring each leaf's exact corresponding parent. Unknown animation-data families and known leaves under wrong or missing parents fail explicitly, even when their bytes could be parsed as a container. Existing unrelated containers, legacy raw rules, bounded tree framing and global attribute IDs remain unchanged. This is framing support, not B1/KA codec support or a skeletal pose evaluator.

Seven authored tree tests exercise exact pairs, dictionary reordering/global metadata, borrowed raw spans, ordinary decode versus opaque rejection, wrong parents, unknown families, every truncated synthetic prefix, escaping envelopes, parent metadata errors, mixed populations and legacy rules. The earlier private candidate's corpus and standalone tests are preparation. Fresh integrated full-project and production-linked purchased-corpus checks are required separately; their actual outcomes are recorded below when complete.

A read-only USA binding audit also establishes that both selected near rigs contain all30 ordinary rotation target names and the root translation target. Names collide between actor models, so binding must be actor/asset scoped. That name coverage does not establish channel slot order, pose consumption or runtime clock semantics. Of18 selected Grandstand animation declarations, six have no exact ID in the selected crowd bank; two further resolved clips involve unsupported B1. No fuzzy name alias, silent fallback or claim that all six original animations are broken follows from this bounded resource mismatch. The concrete source pose consumer remains unidentified.


The integrated full gate passes986 workspace tests, workspace Clippy, four unchanged simulation identities and24 quick-soak scenarios. A separately recorded successful Cargo build identifies the exact production library by compiler-artifact filename and SHA, with unchanged before/after package source snapshots. One harness links that library through `--extern grid_formats`; it contains no copied Tree implementation. Across five purchased banks, the production Tree and ordinary reader agree with the independent decoder for282 packets,5,935 channels,406,808 keys and2,034,040 float32 words, including282 exact reencodes. It retains49 B1 and312 KA payloads as opaque, and validates453 clips with643 ordered packet references;134 clips contain only supported ordinary resource families.

The original full gate is successful. A subsequent private artifact wrapper failed because Windows PowerShell5 treated ordinary Cargo stderr output as a terminating native error; the failed result is preserved. Only the short artifact step was repeated with separate native stdout/stderr/exit handling. The new linked run then completes compile, corpus execution and exact comparison successfully. The unchanged comparator retains its historical draft/direct-module scope string; actual compiler arguments, library receipt and root admission identify this new run as production linked. Its raw label was not rewritten. Exact evidence remains in `local/graphics/crowd-tree01/` and the private `packet-tree-next/head-f4d03c3b-integration01/` directory.

This completes bounded bank framing/resource verification, while the evaluator, concrete pose consumer, runtime binding, clip clock, B1/KA decoding, arm motion and flash rendering remain separate work. No default crowd setting or playable launcher changes.


## Frozen camera-flash material diagnostic (G272)

A default-off `--crowd-flash-preview control|frozen-pulse` diagnostic uses three exact
camera-bearing grandstand placements from the existing Detroit static crowd reader.
Off does not load/register the flash. Control validates source inputs without render
entities. FrozenPulse uses the purchased `flash3.tga` full BC3 mip chain and an
independently authored card adapter: raw RGB, texture alpha times opacity once,
explicit SRC_ALPHA/ONE blending, source depth writing and reverse-Z GreaterEqual.
No scene lights are emitted. Axis normalization, local geometry, double-sided
indices, sRGB, attachment offset and phase0.5 are authored fixtures. They do not
recover source node binding, clock, random scheduler or skeletal animation.

The bounded baseline MSAA4/static reference requires configuration0 (`--aa taa`);
baseline returns before enhanced AA is installed, so the backend here remains
MSAA4. The real default is configuration1. An initial no-AA-argument runner
incorrectly assumed0 and was refused by Control; its failure is preserved.

The first rendered frozen candidate exposed black sky rectangles. Actual Bevy0.19.1
Transparent3d sorts view-space Z plus bias ascending; the source-sky adapter's
positive bias drew it after the depth-writing cards. Correcting that existing bias
to negative preserves its intended background-first order. A real material/sort-key
regression and344 app tests plus Clippy pass. The next three GPU processes pass;
Off/Control raw RGBA match exactly. Frozen changes10,952 pixels, all nonnegative
RGB deltas with alpha unchanged. Root and independent native review find the black
rectangles removed and foreground rails/posts retained. Logs establish three
prepared anchors, not a measured GPU card/draw count.

This admits one frozen baseline snapshot, not animated flashes or original runtime
parity. Private evidence, rejected runs and actual hashes are under
`local/graphics/crowd-flash01/`; G272 records the separate glass regression outcome.
No crowd default or playable launcher is changed.

G272 baseline glass follow-up: historical G271835613... and corrected84d84... both
render the same authored Donington Lacetti side view successfully,120samples each;
decoded1920x1080 RGBA matches exactly. Root native review finds no new glass/sky
edge defect. This is a qualified different-build comparison with new flash paths
defaultOff, not enhanced/DLAA/scene-probe validation. The first attempted old-exe
comparison refused a changed hardlink archive hash before GPU; that failure is
preserved and the lost archive is not represented as the original binary.

## Source cell-selection metric (G289)

### Camera-flash candidate cells and cadence metric

Targeted shared-master analysis of `0x0075C8A0` connects flash cadence with selected source crowd cells. It scans the cell array in source order, selects at most 1000 cells inside a camera-relative distance interval and directional cone, and returns the wrapping unsigned sum of their actor counts. This metric includes every actor in the selected cells; the later spawn function separately filters camera-bearing actors. The distance interval scales with an incoming angle parameter and the cone compares against its cosine. Four-component distance and dot products retain the source pairwise arithmetic order. The constructor supplies near/far defaults of 40/100 and the reference-angle constant has bits `0x3f75be0b`.

A private, independently authored CPU kernel compiled with Rust 1.99.0, edition 2024, optimization enabled and warnings denied through the shared build lock. All seven fixtures passed: inclusive interval and source order, cone boundary, angle-scaled distances, fourth component, 1000-cell cap, wrapping metric and angle forwarding, and diagnostic rejection of invalid inputs. They use explicit synthetic cosine and reciprocal providers. This verifies the bounded kernel's analytical cases, not original floating-point bit parity or live flash behavior. Its finite-input and work bounds are authored diagnostic policy.

The caller's angle convention, signed cadence scalar, source clock, live cell construction and attachment poses remain unverified. No production hook, random timer, guessed point light, animated spectator or default flash behavior is introduced. Before connecting the existing emitter draft, capture actual camera/cell/math inputs and resolve these caller semantics; reuse the existing reciprocal emulation rather than introduce another approximation.
A bounded caller observation at `0x00765140` further establishes a null-checked forwarding wrapper: it supplies the embedded source owner and forwards three pointer inputs, the signed event scalar and the selection angle unchanged to `0x00762710`. It performs no scalar multiplication or angle conversion. The master map has no confirmed entry for this small wrapper; its locally observed return is distinct from a master-verified function boundary. A subsequent exact-target direct-call reference query found no candidates for the wrapper. That negative direct-reference result does not rule out indirect dispatch and does not establish either float's clock/FOV convention. The other updater call remains unexpanded.
## Bounded L4 sampling diagnostic (G303, 27 October 2026)

The existing registered grid-probes/grid-pssg-tree receives one explicit --check-l4-packet234 mode. It links the production Tree and ordinary animation-packet reader directly, then samples one known49-key L4 channel at explicit bank coordinates. Binary interval selection is checked against an independent linear scan; weighted f32 arithmetic and unchanged980key bytes are diagnostic observations. This deliberately separates sampling from the unrecovered producer/units of job+0xc; it does not provide seconds, pose/skinning, S4/KA/B1 or rendered waving spectators.

Exactly one purchased packet234 resource run/195coordinates is planned after a real probe Cargo build; old bracket/corpus tests are not repeated. Existing tree-printing CLI remains intact. Earlier standalone-rustc drafts are superseded by the repository's grid-probes build rule. Actual selected release build and resource run pass:195 coordinates/49 keys with unchanged980key bytes. Independent binary32 reconstruction agrees for every query, interval, fraction and four-lane result. Shared full1137tests/Clippy/four identities/24soak pass; exact receipts and limitations are in G303/G302. Original data and captures stay private under local/.

## Four saved skin influences (G305)

The explicit read_four_weight_mesh API retains all four saved float weights and uchar palette indices through the existing validated mesh parser. The rigid-object and static readers retain their prior behaviour. A meaningful authored elbow fixture distinguishes blended movement from dominant-only approximation and checks exact lanes, signedzero and non-unit sums. This preserves resource data; it does not bind a palette, animate/skin a spectator or recover source clip time. One selected purchased USA female source comparison is planned through the existing grid-pssg-tree probe, using newly extracted independent raw fields. The selected production-linked resource check passes:786vertices,2358position words,3144weight words,3144joint bytes,3468triangle indices and23ordered palette references match fresh independent extraction byte-for-byte. Original resource and all source hashes remain unchanged. Shared full1139tests/Clippy/four identities/24soak passes; exact artifacts/audits remain in G305/G304. A neutral skinned actor is still separate, not established by this preservation check.

## One neutral near actor (G306)

A separate opt-in OneNeutralActor mode prepares one selected USA female mesh through the verified four-influence API, saved actor-scoped hierarchy and23 inverse binds. Source row-vector local*parent and inverse*world palettes must cancel within1e-5, then all786positions/normals are CPU blended once. This app-specific adapter preserves ordinary ancestors and finite raw inverse noise; a noncommuting authored test checks order and wrong inverses. It renders a single ordinary Bevy Mesh with near diffuse/tint DDS/rawUV and an explicitly authored opaque two-sided PBR material/yaw/foot alignment. Default and static cards remain unchanged. Actual462app tests/Clippy/combined-feature build pass. After preserving a private Windows saved-path-verifier failure, GPU-only02 passes both static controls on the same executable, without a rebuild. Actual neutral position/palette errors are3.5762787e-7 and one coherent textured actor is visible in the authored close view. Chairs occlude lower legs, so visible foot contact is not established. Independent actual audit, exact receipts/PNGs and preserved failure are recorded in G306. No original clip clock, runtime active LOD, wave, flash or source pose parity is claimed.

## One authored forearm pose (G307)

A separate one-arm-pose mode applies a fixed20degree local-Z delta to the saved left forearm after neutral rig/vertex validation. Saved local translation and neutral world placement/foot alignment stay fixed; hand/finger descendants are recomputed through the same hierarchy. All four source influences are used for affected vertices, with nonaffected neutral data untouched. One mixed hand/root-pivot fixture tests deformation and an exact unchanged control. This is an authored static pose, not waving or recovered source animation. Actual463app tests/Clippy/combined build and two1920static baselineMSAA4 controls pass.104vertices move in the selected7-node/3-palette subtree, maxdisplacement.13628364source units; neutral placement/error payloads stay exact. Root sees a coherent raised forearm/hand, while legs remain chair-occluded. New neutral PNG is byte-identical to the G306 neutral image. Exact artifacts/audits and limits are in G307; no native animation/clock/default or foot-contact claim follows.

## First stored-key interpretation (G308)

One static one-key-hypothesis mode decodes the first forearm key from ordinaryS4 packet235 of f_gs_s1_ex_03. A nontrivial first Finger01 basis control supports the explicit XYZW row convention; near-unit normalization and absolute-local3x3 replacement remain authored diagnostic choices. DeltaYes/reference/receiver semantics are unresolved. All other actor locals/root translation/neutral placement remain saved; whole bank framing reads L4 bytes, but root L4 values are neither decoded nor applied. Actual464app tests/Clippy/combined-feature build and two static baselineMSAA4 views pass. The first stored forearm key moves104vertices with maxdisplacement.18084855source units; root sees a coherent forearm/hand change with stable torso/framing. Neutral PNG is byte-identical to G307. Finger basis error1.3411045e-6 passes the dynamic convention control. This validates only this bounded diagnostic, not the unresolved native DeltaYes/reference/receiver/clock policy or full animation. Evidence and exact hashes are in G308.

## One finite forearm sweep (G311)

One opted-in actor retains the selected S4keys1/2 once and traverses their admitted positive-dot spherical interval in31 authored Extract-frame steps180..210, then holdsRight. Raw source-guided sine weights and downstream authored normalization/absolute-local receiver remain separate; endpoint copies are authored preservation, not native endpoint bit parity. Only three palette chains are folded with the previous f32 association; source root/neutral foot/yaw/other joints and682unaffected vertices stay neutral. The owned mesh updates positions/normals/AABB; three sparse screenshot chains verify real entity/target/Extract-frame associations, not GPU vertex identity.

After preserved compiler/Clippy failures, actual466app tests/strictpackage+combinedClippy/release and two baselineMSAA4 runs pass.31Extract receipts and3callbacks produce5nativePNGs. Root sees a coherent progressive forearm bend, stable torso/framing and no obvious joint/UV defect. Final PNG equals sparse30, Neutral equals G308 exactly. Feet remain occluded. Exact artifacts/failure history/selected7input and598source checks/cleanup are in G311. Native clock/DeltaYes/reference/fullpose, whole crowd animation, LOD and default acceptance remain open.

## Concrete crowd pose receiver identity (30 October 2026)

Read-only reference snapshots now identify the receiver stored at crowd actor+0x170 (controller+0x0C) as `NeAnimDefaultSlotArrayOutput`. Four sampled actors belonged to the actual 17-actor crowd job in the loaded Detroit stadium reference. Their installed vtable, `neanim_default_slot_array_output_vtable` (0x00D397E8), has callback `neanim_default_slot_array_output_consume` (0x00AC5850) at slot+0x24. The existing 0x0074F720 call therefore has a concrete receiver target for this observed population; this closes the earlier type-identity gap without a debugger or breakpoint hit.

The type-query entry `neanim_default_slot_array_output_type` (0x00AC6F20) returns runtime descriptor `neanim_default_slot_array_output_type_descriptor` (0x00EC2558). Its live+4 pointer names `neanim_default_slot_array_output_type_name` (0x00D39830), the exact original class name above. Disk descriptor bytes are zero-filled, so static zeros alone could not identify the type. Live vtable and callback code matched the pinned unpacked analysis image.

All twelve primary/secondary/combined buffer headers read across those four actors contain 35 slots, followed by value-array and weight-array pointers. Corresponding arrays alias across the sampled actors. These are non-atomic header observations: no float4, weight or matrix arrays were captured, 35 is not established as a joint count, and the buffer actually selected at 0x0074F9B3 was not observed. The reference moved from root-controlled race pause to Instant Replay; no paused simulation clock, active clip, Delta/reference composition or pose parity follows.

The saved receiver assembly now resolves the local write rules below. The remaining next boundary is the concrete scene-binding provider at receiver+0x2C, its selected target arrays and the upstream initialization of prior local transforms. Native clock, Delta/reference preparation, full crowd animation and rendered compatibility remain open.

Private evidence is in this graphics-delivery worktree's `local/handoff/drafts/crowd-receiver-live16/`: `FINDINGS.md`, five bounded snapshot receipts, static type/callback proof, lookups and manifest. The total requested process-memory read was 6,284 bytes with query/read access only. The initial restricted process-visibility failure and rejected outer-object view are retained; the corrected route uses the embedded crowd manager at outer+0x70. No original-process write, input, suspension, debugger attachment, new decompile, build or renderer change was made by this audit.

## Receiver write and binding rules (30 October 2026)

Static analysis of 0x00AC5850 establishes that slot weights gate writes: either signed zero skips, while a finite nonzero weight permits the same write without multiplying the value. Null targets also skip. Skipped slots still consume their parallel value/weight/binding entries and preserve existing local transforms; this callback does not restore a missing channel to bind/reference pose. The original comparison also permits unordered NaN weights, so a finite-input guard would be an authored safety policy.

Semantic1 calls the existing quaternion writer 0x00AC67A0 with target+0x50. It normalizes all four quaternion lanes through reciprocal-square-root/Newton arithmetic and replaces three basis rows, setting their W lanes to zero and retaining translation. No reference/destination orientation is multiplied here, and the writer has no zero-norm fallback. Semantic3 replaces translation XYZ at target+0x80 while preserving W. Semantic2 preserves basis W and either scales the basis rows when rotation was successfully written earlier in this callback, or replaces their XYZ with a diagonal scale when no rotation was written. The rotation marker array is cleared each callback; group order therefore matters, and scale-only does not preserve an earlier local rotation. Semantic0 follows the recovered Euler path below; semantic4 writes parameters through a separate type/setter path whose complete contract remains open. These branches do not establish upstream Delta/reference policy.

Semantic0's saved 0x00AC59D7–0x00AC5D3D branch takes XYZ angles in radians: 0x00AC5AD5–0x00AC5B44 multiplies by the stored approximation to2/pi, chooses an integer quadrant and subtracts separate high/low pi/2 terms. The polynomial/quadrant path at 0x00AC5B47–0x00AC5C59 supplies sine/cosine lanes; the unpack/shuffle/product sequence at 0x00AC5C73–0x00AC5D20 constructs the stored-row product `Rx(x) * Ry(y) * Rz(z)` in the established row-vector convention. This explicit product matters when adapting to a column-vector library. Input W is masked to zero; stores at0x00AC5CD3,0x00AC5CFE and0x00AC5D20 replace basis XYZ while preserving destination W and translation. The successful write marks rotation at0x00AC5A18, so a later scale group uses the newly written basis. No prior/reference orientation is multiplied here. Exact SSE association, rounding and exceptional-input behavior are not interchangeable with a generic Euler constructor or standard sin/cos by assumption.

The marker rebuild at 0x00AC6660 uses 0x00AC6460 to assign dense IDs by the first exact, case-sensitive occurrence of each complete target name across flattened semantic groups in a selector. Duplicate complete names reuse their earlier ID, including across rotation/scale groups; any `#` suffix remains part of marker equality. The marker ID is distinct from a target-node index, channel ordinal and skin-palette index. The slot-count/name/first-match helpers are 0x00AC8720, 0x00AC8760 and 0x00AC88E0. The earlier 0x00AC47B0 helper is only an object+0x2C getter, not a blend operation.

A separately registered `NeAnimDefaultSceneBinding` path supplies compatible target arrays through virtual+0x24 (0x00AC4810), using selector records with stride28. Its rebuild paths traverse a supplied scene and match each entire node name against the target prefix before the first `#`; leading-`#` targets are excluded from that traversal. Already resolved entries retain the first traversal match. The 0x00AC4BA0 variant additionally canonicalizes duplicate complete names and attempts a separate unresolved-target resource lookup; its complete fallback/type scope remains unverified. This target-prefix rule differs from complete-name marker equality. Neither pointer-table construction nor marker initialization resets node local transforms.

The actual crowd receiver+0x2C provider type, selector contexts, 35-slot target/group order, selected output values and prior-local/reference initialization were not captured. The default provider path is source verified; its live connection to those sampled actors remains unknown. Existing USA rig name coverage does not fill this gap or make35 a joint count. The next general implementation must keep actor-scoped target binding, prior locals and the independently resolved skin palette explicit; no blanket bind reset, clock guess or track/actor exception follows.

Private evidence: this worktree's `local/handoff/drafts/crowd-receiver-semantics17/` and `crowd-binding-contract19/` contain selected assembly, address lookups, source pins and findings. `crowd-receiver-cpu18/` contains an independently authored partial CPU draft whose earlier10 synthetic quaternion/scale/translation tests passed; that version rejects Euler/parameter branches. `local/handoff/drafts/crowd-euler-branch21/` adds the saved Euler assembly slice, bounded constant pins, exact instruction associations and an authored binary32 Python model. Its12 trig controls passed, and a noncommuting case distinguishes the recovered XYZ product from all five other axis orders. These are model checks, not original function execution or native parity. The optional private Rust Euler extension and its3 additional tests are **uncompiled and unrun**; the earlier10-test result does not validate that extension. No production port, new decompile, live read, renderer edit or application build was performed for these findings. Concrete crowd provider/reference initialization, active slot binding and clock remain open; recovering this branch does not establish full crowd animation.


### Standalone receiver control (G339)

The private Euler extension now actually compiles with rustc1.99.0 and passes
14 standalone tests. These include a noncommuting radian XYZ case, preserved
basis W/translation, and both Euler-before-scale and scale-before-Euler orders.
Earlier attempts stopped before compilation due to private PowerShell helpers;
the repaired runner passed a real hash-only preflight and then ran under the
shared build lease. Receipts and the complete test output are in
`local/handoff/drafts/crowd-euler-cpu22/`. This validates the independently
written CPU model's stated controls, not execution of the original function,
full native arithmetic, actual provider/reference initialization or crowd clock.
No rendered animation or production pose evaluator is supplied by this check.

### Serialized scene-binding reference (G339)

The receiver's `+0x2C` field now has a recovered named reference route:
`sceneBinding`. Metadata `E52084` pairs that name at `CF5004` with key
`EC2510`; the receiver deserializer supplies destination `receiver+2C` to
`773AB0`. The reference adapter's type query returns descriptor `EC2490`,
registered as `NeAnimSceneBinding`, and its resolved-pointer callback `7D9F10`
stores the lookup result through that destination. The observed small callback
extent is four instructions ending at `7D9F19`, not a newly established larger
master function extent. The starting-`#` reference path resolves an internal
name in the owner's context. The full external resource syntax was not traced.

This establishes the declared reference type and assignment path, not the
concrete provider allocated for the crowd. Neither the actual serialized
reference value nor a live provider vtable/selector array was captured. Do not
substitute `NeAnimDefaultSceneBinding` or assume 35 joints from the prior
35-slot snapshot. Private source anchors and an unexecuted minimal future read
plan are in `local/handoff/drafts/crowd-scene-reference24/`; no original launch,
UI, process write or new decompilation was used for this small static check.

### Pure S4 sampling control (G339)

The existing registered L4 probe already covers explicit-coordinate sampling
(G303); it was reused rather than rewritten. A separate private ordinary-S4
candidate now compiles and passes eight authored controls, with the fourteen
imported reader/bracket tests filtered out. It uses the production packet types
and existing strict bracket implementation, accepts an explicit caller-supplied
bank coordinate, and preserves the recovered raw-slot rules: source dot-product
association, strict threshold, unnormalized near-dot LERP, and the negative-dot
spherical path without a shortest-path sign flip. No gameplay clock conversion,
provider selection, output-slot mapping or bind reset is introduced.

The controls include an independent great-circle oracle, threshold and dot-order
cases, endpoint/interior intervals and explicit malformed-domain refusals. Rust
host trigonometry with f32 staging is a numerical candidate, not native x87/CRT
bit parity. Synthetic packet envelopes do not establish purchased-bank admission.
No production sampler or rendered crowd animation is delivered by this check.
Actual receipts/source pins: `local/handoff/drafts/crowd-s4-sample25/`.

### Shared ordinary packet sampler (G342)

`grid-formats::anim_packet::Packet::sample` now shares ordinary L4/S4 raw-slot
sampling with the registered L4 probe. The caller supplies the bank coordinate;
this does not introduce a gameplay clock, rig, pose, binding or active-clip rule.
The reader remains unchanged, including duplicate-time admission. Sampling has a
separate typed refusal policy for strictly increasing finite keys and arithmetic
domains; callers must not reinterpret a sampling refusal as unreadable resources.

The recovered S4 raw-dot association and strict threshold are preserved, without
normalization or shortest-path sign flipping. Host trigonometry with f32 staging
still does not establish native x87/CRT bit parity. Full-channel validation is
O(keys) per call and is not yet a crowd playback performance design.

The production module compiles and passes fifteen selected tests: eight new
sampling controls and seven retained reader tests. Ninety-three other library
tests and all integration tests were filtered out by this targeted run; they are
not included in that pass. The decoded duplicate-time controls call the actual
reader for both families, then verify the stricter sampling refusal separately.
Workspace Clippy and all 1295 workspace tests pass. A freshly linked registered
probe checks the purchased bank at 195 coordinates over 49 keys and preserves
all 980 input bytes. This is the relocated helper passing, not reuse of G303's
historical result. Receipts and source/binary hashes are under
`local/graphics/crowd-sampling-api01/`. Live clock/pose parity remains unverified.

### Selected packet-range clock configuration (G344)

[D, selected static paths] The known crowd controller advances its timer using
an incoming scalar unchanged, then submits the mapped bank coordinate to packet
evaluation. The producer of the crowd job's `+0x0C` scalar is still unknown;
seconds, frames and normalized time are not interchangeable proven labels.

| Address | Recovered role |
|---|---|
| `0x0074F530` | `crowd_select_pair_reset_timer`: installs the selected pair, sets extent and mapped span from the same argument, sets offset, repeat count0, seeks0 and enables advancement. Stop-policy byte is retained. |
| `0x0076C7A0` | `crowd_select_pair_from_range`: successful range A,B supplies offset A and extent/span B-A. |
| `0x0076C890` | `crowd_select_flagged_pair_from_range`: same range configuration with an auxiliary controller flag; not a recovered speed parameter. |
| `0x00AC3E00` | `neanim_aggregate_packet_ranges`: nullable packet list range reduction through virtual+0x38. |
| `0x00B32970` | `crowd_s4_get_header_range`: selected ordinary S4 vtable callback returns native header+8/+C. |
| `0x00B34560` | `crowd_l4_get_header_range`: corresponding ordinary L4 callback returns header+8/+C. |
| `0x00ACACE0` | `animation_set_mapped_span`: changes mapped span with requested/mapped coherence updates. |
| `0x00ACAB10` | `animation_set_mapped_offset`: shifts mapped output by the offset difference and reconstructs requested input where allowed. |

For a positive finite nonzero selected duration D=B-A, span S=D, offset O=A
and repeat count0, the local mapping has unit slope and periodic repetition:
requested input remains separate from mapped output, with offset added after
wrapping. Source unsigned quotient conversion, finite-count behavior and negative
coordinates must not be replaced blindly with Rust casts or Euclidean remainder.
The range reducer initializes maximum with positive FLT_MIN_NORMAL, not negative
FLT_MAX; empty, negative-only and NaN domains need their actual source policy.

A caller flag can subsequently seek the absolute request B, rather than B-A.
For A=2,B=6, reset maps to2; that later request6 maps to4. Calling this a retained
final endpoint would be incorrect. Advance disables after mapping an overshoot
only when the stop-policy byte is false; equality does not stop or clamp output.

These facts close selected range-to-configuration and mapped-coordinate edges.
They do not establish every selected packet family, header construction from keys,
live instance parameters, real-time playback speed, provider binding or rendered
pose parity. No clock API or production seconds-to-bank conversion is introduced.
The eight proposed arithmetic controls in the private constraints note are not
implemented or run. Shared lookups/cache and bounded instruction windows were
reused; no new decompilation, original process or GPU run was needed. Evidence:
`local/handoff/drafts/crowd-clock-contract29/`.

## Authenticated scene provider and target names (G346)

On 30 October 2026 a fresh owner-started Detroit reference session supplied a
bounded read-only snapshot of one job-owned crowd actor. The reader authenticated
executable path/hash, exact process creation time and selected live code, then
followed the named OrganismPlugin registry entry through its manager, job actor
membership, controller and receiver. Before/after pointer associations agreed;
these external multiword reads remain non-atomic. No original function was called.

The actual receiver's scene provider installed vtable `0x00D39734`. Its type query
at `0x00AC55E0` is the six-byte constant return of descriptor `0x00EC24D0`.
Registration `0x00C7C4D0` and factory `0x00AC5650` link that descriptor and table to
`NeAnimDefaultSceneBinding`; the runtime descriptor/name and source getter
`0x00AC4810` were also checked. A shared-master decompilation request for the tiny
query returned MISS, so the type proof uses its exact instructions and registration,
not invented pseudocode or a native virtual-function invocation.

For this actor, selector zero's flattened group count and all three current pose
buffer counts were 35. The name reader followed the source interned-string lookup
`0x00AFF440`, preserving exact bytes and order, then checked regular non-null target
node names. Thirty-one slots had matching non-null targets; four entries named
Point01 or MATTS CAMERA were null. Repeated names remain repeated source slots.
This is not a universal skeleton size, a palette-index zip, or evidence that all
crowd actors use this provider. No matrices or prior-local/reference values were
read, and the buffer actually forwarded by the running callback remains unknown.

The same snapshot retained raw timer fields after checking its known type: request
and mapped output both had bits `0x3CFB9303`; input extent and mapped span both
`0x3D088889`; offset and repeat count were zero, and the two policy bytes were one.
These are one observed instance's raw fields. They do not identify seconds,
playback speed, clip duration, pause behavior or production clock defaults.

Private evidence, retained in full:
`local/graphics/original-crowd-provider32/`, with capture-provider01.json,
capture-selector02.json and capture-names-timer03.json (2276, 2835 and 5467 requested
bytes respectively). The reviewed readers and static type proof are under
`local/handoff/drafts/crowd-binding-capture32/`, `crowd-provider-identity33/` and
`crowd-binding-capture34/`. This closes a concrete provider/name association;
rendered animation and native pose parity remain open.

## Source of the crowd job scalar (G346, 2 November 2026)

The previously missing job store is now identified. Constructor `0x0076EA20`
allocates the concrete job, installs vtable `0x00CF5A98` and inserts it into the
manager job vector. Scheduler `0x00764700` loads argument five at `0x00764875` and
stores that unchanged float at job+0x0C at `0x0076487A`, before either queued or
direct dispatch. Argument four separately supplies job+0x50; conflating these two
inputs would give the animation timer the wrong scalar.

Caller `0x005C8970` resolves the named OrganismPlugin and forwards plugin+0xA4 as
argument five. Its virtual+0x18 callback `0x00639EA0` copies its own first argument
unchanged into that field at `0x0063A034`. Static initializer `0x00C782C0` registers
the plugin and its concrete table. Combined with the existing update research:

`plugin callback arg1 -> plugin+A4 -> scheduler arg5 -> job+0C -> 76D420 -> 74F720 -> ACAC50`.

No arithmetic conversion occurs on this forwarding route. The indirect lifecycle
dispatcher that supplies the callback argument has not been identified. Registry
xref/list-construction evidence does not prove an update call, and physics frame
clock units cannot be transferred to this independent path. Units and pause/replay
scaling therefore remain unknown; Packet::sample keeps its explicit bank coordinate.
No clock API or renderer elapsed-time fallback is introduced. Private source/cache
proof and bounded negative dispatcher audit: `local/handoff/drafts/crowd-clock-producer35/`,
`crowd-clock-producer36/` and `crowd-clock-dispatch37/`. No new original session or
native execution was needed for this static continuation.

## Concrete controller setup and initial slot buffers (G346 continuation)

Actual caller `0x0076F6CE` inside `0x0076EA20` invokes controller setup
`0x00763160` with the definition and actor+0x1D8 scene pointer. The earlier
actor setup `0x0075D630` stores its third argument unchanged at that scene field.
The controller creates the authenticated NeAnimDefaultSceneBinding and
NeAnimDefaultSlotArrayOutput; definition adapter `0x00AC4900`, scene-list adapter
`0x00AC4FF0` and receiver adapter `0x00AC6170` supply their actual inputs.
Provider and receiver virtual+0x28 calls select the known marker rebuild methods.
This establishes a concrete setup path rather than a merely compatible factory.

Setup queries the dynamic selector-zero slot count through `0x00AC8720`, creates
three headers and explicitly zeros every slot value (16 bytes) and weight
(4 bytes). These are setup-time zeros, not identity quaternions or a per-frame
node reset. The value/weight storage comes from caller manager pools; live
snapshots previously showed aliasing. Independent persistent pose storage for
every actor, scratch lifetime and concurrency policy are not established.

The scene originates in a prior bank creation/clone callback. Its child local
matrices and exact reference-pose semantics remain unknown. Preserve explicit
prior locals in receiver experiments; neither root identity nor zeroed slot data
justifies manufacturing a bind pose. Clock units, active forwarded buffer, native
pose parity and production crowd animation remain open. Private retained source
proof: `local/handoff/drafts/crowd-controller-setup39/` (Python 3.14.4,
Capstone 5.0.6, shared cached master/PE, no new original process or decompilation).


## Current bank identity confirmed (3 November 2026, G346)

An owner-authorized read-only snapshot of the original Detroit race confirmed
three current crowd-bank tables at `0x00D46A80`, each with slot+0x1C targeting
`0x00BA11C0`. Their installed table bytes match the pinned analysis executable.
The selected actor scene also equals its current selector-zero provider scene;
identity and association brackets agree. The capture requested3215bytes total,
including352new bytes, without suspending or modifying the process.

This closes the previous conditional bank-type boundary. It does not identify
which bank originally produced that actor, recover construction history, prove
reference child locals or establish clock units. Continue with the authenticated
clone method before choosing a reference pose. Detroit is only a reference: the
production path must consume shared crowd formats and per-track placement/LOD
data wherever present, and needs representative cross-track validation.
Private evidence: `local/graphics/original-crowd-bank42/`; capture/review/pins:
`local/handoff/drafts/crowd-bank-capture42/`.


### General renderer coverage contract

The existing shared placement reader was checked against97route files; this is
format coverage, not restored crowds. The current preview still hardcodes USA
resources, seated groups and Detroit route8. Removing its route guard alone
would retain those omissions and is not a general fix.

A shared consumer must resolve the track-level organism dataset and definitions,
then the current route-level placements. Preserve regional aliases, variants and
standing/seated/leaning groups; report unresolved or unsupported groups instead
of silently dropping them. Donington0, Shibuya0 and Detroit8 are representative
validation fixtures, never a production whitelist. Moving paths, source LOD,
cloth, native timing and full posed rendering remain separate open boundaries.
Private source/cache audit: `local/handoff/drafts/crowd-cross-track-coverage01/`.

Shibuya track metadata was subsequently read directly: its explicit resources
select `cr_jpn_billboard`, `cr_male_jpn` and `cr_female_jpn`, alongside shared
animation, camera-flash and marshall resources. This closes the filename/alias
gap for that dataset. It contains no regional-definition/platform/LOD selector;
do not infer the runtime definition-selection rule from filenames. The typed
resolver and automatic selection producer remain open. See coverage01
`SHIBUYA_DATASET_ADDENDUM.md` in private evidence.


### Confirmed local-matrix copy stage

Offline continuation of the captured ROOTNODE route reaches the common typed
clone path. The copy helper transfers all64bytes of the existing source local
matrix at+0x50, then recursively dispatches each child through its own class.
Attachment and deferred-reference/finalization hooks follow. This proves a copy
stage, not final bind/reference semantics for every child or a per-frame reset.
Actual source-bank child classes, prior template state, active output and clock
units remain open. Preserve explicit prior locals in receiver experiments.

| Address | Observed role in this bounded source chain |
|---|---|
| `0x00BA11C0` | Common clone wrapper and later fix-up dispatch |
| `0x00BA0260` | Per-node virtual copy dispatch |
| `0x00BBCBA0` | ROOTNODE copy callback |
| `0x00BA0690` | Common node copy setup |
| `0x00BA12D0` | Local-matrix copy and recursive child construction |
| `0x00BA1280` | Child attachment and virtual hooks |
| `0x00BA1410` | Bounded adapter/map support in the clone path |
| `0x00BA09B0` | Deferred-reference/finalization work |
| `0x00741080` | ROOTNODE slot+0x20 returns zero; other classes unproven |

Private source proof and capture verification:
`local/handoff/drafts/crowd-bank-clone43/`. Python3.14.4 and existing Capstone5.0.6
used the pinned PE and shared master function extents; no new decompilation or
original access was required. No rendered-animation compatibility is claimed.


## Shared regional context and definition lookup (G346 continuation)

The concrete OrganismPlugin resource callback at `0x0064A730` derives its
regional context from resource userdata containing the case-sensitive word
`billboard`, rather than a track name or filename. Under its initialized
lifecycle, the shipped billboard aliases select Europe, USA and Japan; an
empty/undefined suffix becomes `europe`. This does not establish malformed or
repeated-resource lifecycle behaviour. Initialization is `0x006524D0`.

For type definitions, the call at0x0064AA44 into `0x00759B10` supplies separate
`generic` and regional definition contexts, plus `generic` LOD and map contexts.
Named-table resolvers `0x00771280`, `0x007712D0` and `0x00771320` use source
case-insensitive comparison. Runtime distance/budget scheduling remains open.

Inside the parser, each instanceMap crowdDef name is looked up in the regional
set first, then generic if the set or name is missing. `0x00771070` compares
the full name and selects the first match within that set. One whole definition
index is stored; this branch does not merge generic and regional fields. An
absent attribute or both misses retains an unresolved index. No other region
is searched. Shipped ASCII case behaviour is established; non-ASCII CRT locale
policy is not. Duplicate rejection in an independent loader must be labelled
authored admission rather than native first-match compatibility.

The retained metadata has30generic instance maps: for each inspected regional
context eight use regional definitions and22need generic definitions. These
are metadata-resolution counts, not runtime population counts. A regional-only
resolver would omit generic officials/crew roles and cannot be the shared
solution. Unknown/unresolved groups and alternate variants must remain visible
to the caller; no silent omission or field merge.

Private source evidence: `local/handoff/drafts/crowd-definition-producer44/`
and `local/handoff/drafts/crowd-definition-resolution45/`. These bounded offline
findings use existing PE/master caches and prove no rendered animation, clock
units, child reference pose, runtime LOD or complete all-track compatibility.


### Concrete update dispatcher, clock units still open

The list owner at table0x00D08490 has virtual+0x04=`0x008841A0`. This dispatcher
reads an incoming double through a pointer, converts it to float and forwards
it to plugin virtual+0x18 for a ready plugin whose record has no named override.
The resulting argument joins the earlier source chain through0x00639EA0,
plugin+0xA4 and the concrete animation job. No time-unit factor is present in
this conversion; the caller still determines the unit.

The literal-directed purchased `system/renderpriority.xml` explicitly contains
the ordinary OrganismPlugin update entry, followed by separately named
postAnimationUpdate and jobSync entries. List construction distinguishes the
ordinary virtual callback from named overrides. Successful loading and runtime
state gates remain prerequisites; no live callback hit was observed here.

`0x008A23A0` constructs the list owner, `0x008AF080` selects configuration
categories and `0x008A2470` builds plugin/override records. Only the first three
known table entries were attributed; adjacent data was not assumed part of it.
The indirect scheduler caller and incoming double producer remain unknown.
A similar physics task ABI or plausible float magnitude does not establish
crowd seconds, pause/replay scaling or a fixed-step fallback. Private exact
source/configuration proof: `local/handoff/drafts/crowd-clock-dispatch46/`.


## Shared typed metadata preparation (G352, local)

`grid-app/src/crowd_population.rs` now contains the common dataset and
definition resolver. It uses the existing XML graph, binary definitions and
placement readers; it does not introduce another XML parser, track whitelist
or elapsed-time animation policy. Explicit primary/fallback context applies
the recovered regional-first whole-definition lookup. Supported ASCII name
comparison follows source order; unsupported comparison domains and unsafe
selected resource references remain explicit admission failures.

Complete source documents, unknown metadata, map/variant alternatives and
unresolved/moving groups remain available to the caller. Metadata accounting
is separate from rendering and does not duplicate source actors when several
map or texture alternatives exist. Shared default/region callback lifecycle is
not automatically modeled by the explicit-context API.

The existing bounded preview consumes this resolver instead of substring
resource matching and an independent USA definition traversal. Its diagnostic
route/mode limits, numerical policy, selected subset and renderer remain
unchanged. This is a real consumer of common preparation, not restored normal
all-track animated crowds. On the fresh integrated source, all27authored/purchased metadata tests and
the existing numeric/atlas/row control pass. Combined-feature Clippy and the
full1388-test gate, four identities and24soak scenarios also pass; this does
not establish rendered animation or native clock/pose/LOD compatibility.
Private review/pins: `local/handoff/drafts/crowd-metadata-consumer46/`; actual
applied hashes and checks: `local/graphics/crowd-metadata01/`.

## Typed child copy and update lifecycle (G355)

Registered NODE and JOINTNODE classes now have concrete source factories and
copy callbacks: NODE factory0x00BA14B0 installs table0x00D46070; registered
JOINTNODE factory0x00BCE540 installs0x00D49348. Their readers reach the named
TRANSFORM field and their copy callbacks use the common source-local copy stage.
Both identified slot+0x20 finalizers return zero. The earlier derived factory
0x00BBCB00 is not the registered JOINTNODE factory.

Three selected dataset-referenced rigs each contain23nonidentity joint locals
and9nonidentity ordinary helper locals. Preserving only palette joints or
resetting these children to identity would discard saved transforms. The
existing diagnostic rig already retains these locals and resolves the ordered
named skin palette separately; no missing preservation bug was found there.
Its ordinary-helper/inverse-order numeric controls were inspected, not rerun
for this source-only audit. Selected graph counts are not all-regional limits.

This identifies source schema and copy stages, not the current bank's child
classes, source-at-clone history, SKINNODE/derived-class fixups or native
per-frame reference initialization. ROOTNODE hooks also maintain typed lists;
these observations are not an all-graph no-mutation proof. Do not replace saved
locals with inverse binds or introduce a blanket reset policy. Private exact
factories, table slots, schema, asset graph hashes and consumer audit:
local/handoff/drafts/crowd-node-reference56/.

### Finalise success and scheduled plugin updates

Pre-registration0x006030F0 passes the actual plugin-list owner to0x008840B0.
For an ordinary configured finalise record, plugin state2 invokes virtual+0x14;
only a successful AL promotes state to3, the established update-eligibility gate.
The actual OrganismPlugin callback0x0064AC60 can succeed with a null manager, so
state3 does not imply actors or animation jobs exist. With a manager,0x007704E0
forwards the established job setup result; earlier helper returns are not
combined into a transactional success value.

Registration0x005EB6A0 separately queues that same owner as phase5,
`Plugin update`, through0x0087E2D0. Its zero-period record is0x28bytes; append
helper0x008BA1F0 copies it into the bounded pending container. A full container
returns failure, which these registration wrappers do not check. This is source
control flow, not an observed runtime overflow. It does not identify the active
execution queue, double producer, time unit, pause/replay policy or concurrency.

The sole direct registration caller reaches an explicitly unassigned master
address; read-only shared decompilation returned a recorded miss. No function
boundary was invented from a prologue, and unrelated nearby/offset-matching
objects were rejected. The exact missing edge remains the typed scheduler
initialization/queue consumer and the incoming double passed to ordinary update.
Do not join it to physics seconds by ABI resemblance. Private proofs and finite
negative findings: crowd-lifecycle-readiness52/, crowd-task-registration53/,
crowd-task-container54/ and crowd-outer-lifecycle55/ under local/handoff/drafts/.

Crowd audio is a separate existing implementation: see [AUDIO_RESEARCH](AUDIO_RESEARCH.md),
section31, and grid-app crowd_sound. It already consumes route crowd cells and
ReactiveCrowd events; visual animation is not a prerequisite for that playback.
Gasps/recoil and original RNG remain separately documented audio limits. This
audit adds no audio, rendered crowd, clock or default-policy change.

### Shared instanced-stream layout

The shared initializer `0x00B9ADE0` computes each stream's byte size from the
actual format record, stores cumulative offsets and assigns a common stride.
Applied to the five established crowd instance descriptors, it gives:

| Stream | Byte offset | Byte size |
|---|---:|---:|
| Instanced0 | 0 | 12 |
| Instanced1 | 12 | 8 |
| Instanced2 | 20 | 4 |
| Instanced3 | 24 | 4 |
| Instanced4 | 28 | 4 |

The resulting instance stride is 32 bytes. Instanced3 uses the native
`uint_color_argb` format record and occupies bytes 24–27. This is a shared CPU
layout/allocation contract, not a recovered GPU channel interpretation. It does
not establish component normalization or the writer connecting saved
`textureShift` to the shader input; no quarter-atlas UV rule follows. Animation
clock, reference initialization and native pose/LOD policy remain separate.

Exact 229-byte instruction evidence, shared-master cache hash and descriptor
arithmetic receipt: `local/handoff/drafts/crowd-interleaved-layout86/`;
format identity: `local/handoff/drafts/crowd-native-format75/`.

### Named blend payloads and the concrete selector boundary

[D, selected source paths] Animation-data setup `0x0076CE00` reads the actor
controller's parsed blendSet index. A nonzero index resolves three named-map
payload addresses and passes them to `0x0074F620`. That setter retains the
left/middle/right addresses and initializes the existing timer with zero extent,
span, offset and request; it enables advancement without changing stop policy.
This does not establish usable duration, units or initial/reference pose. The
blendSet record and textureShift variant record are distinct types.

The nonzero branch of `0x0074F720` consumes each payload as two words: the first
is the `0x00AC3D90` evaluator receiver, the second a separate argument. It always
evaluates the middle payload and the sign-selected left or right payload at the
same mapped timer coordinate. For finite scalar x, their weights are1-abs(x)
and abs(x); this body does not clamp x. It selects x from controller+0x50 or+0x64
according to byte+0x6C. Those producers and exceptional arithmetic remain open.
The `0x00AC47B0` getter supplies the composition context to `0x00ACDC10`; the
combined buffer is forwarded to the established slot receiver. The map pair's
producer, ownership/type, resource support and later duration changes remain
unresolved. A payload address is not established as a direct clip object.

For index zero, setup calls `0x0076CB90` with literal zero. Its actor-state and
selection-bookkeeping gates may return without reconfiguration before reaching
the established range/pair selectors. It is not an unconditional pose reset.
Its candidate routine `0x0076C640` consumes five contiguous aggregate words:
actor+0x144,+0x150,+0x14C,+0x154,+0x158 at input+0,+4,+8,+0xC,+0x10.
They are passed through a shared helper into animation-data+0xD0 storage lanes
+4,+8,+0x10,+0xC,+0x14 with matching resource-definition words. Their semantic
names, assignment/predicate behavior and policy are unproven.

The selector then loads resource=*[animationData+0x7C] and calls `0x00AD43D0`
with wrapper=*[resource+0x18]. This small generic wrapper clears a caller byte
and calls virtual+8 on delegate=*[wrapper+4]. It passes the callback's EAX
through unchanged; its inferred void pseudocode prototype is incomplete.
`0x0076C640` invokes virtual+0x10 on that returned object with result/iterator
locals and obtains the candidate pointer from the pointed record's+8 word.
`0x0076CB90` subsequently reads candidate+0x1C. No concrete delegate vtable,
constructor, selection algorithm or randomness is identified by this wrapper.
The next boundary is the actual installed resource/wrapper/delegate class and
callback target, not another generic helper chosen by address proximity.

These contracts join setup to selected evaluation and candidate dispatch; they
implement no animation. Current saved captures do not cover the required
resource pointer chain. Runtime object identity, native clock units and
pause/replay behavior, prior/reference locals and the nonzero map-pair producer
remain open. The bounded original-reader plan remains disabled while the owner
computer is busy. No original read, rendered crowd or native pose comparison
was performed for this consolidation. Private provenance: crowd-postsetup-controller90/,
crowd-three-payload-setter91/, crowd-named-payload-consumer95/,
crowd-state-candidate97/ and crowd-selector-interface98/ under local/handoff/drafts/.
The97/98 source functions were each decompiled once through the shared master
under the machine lease; this consolidation reused those results without new
Java, decompilation, address expansion, renderer or application checks.


### Shipped selector coverage and ordinary playback priority (G375)

Bounded purchased-data decoding through the existing binary-XML decoder finds
27 animation selectors in crowdDefs.xml. All27 declare blendset_none; all36
instance-map entries (six ps3, thirty generic) resolve to those selectors. With
that selected resource and no later mutation, the recovered zero-index setup
therefore reaches0x0076CB90 rather than named triple blending. G370's nonzero
branch remains valid source research but is not the shortest route to ordinary
shipped spectator playback.

Among18 discovered organism track datasets,15 circuit records reference the
shared crowd animation bank and three garage records the frontend bank. Use
the existing dataset-owned alias resolver; a common clip bank does not make
rigs, placement, appearance or LOD interchangeable.

The zero-mode delegate, scheduler clock consumer and prior actor joint locals
remain separate missing joins. Existing captures lack even the manager+0x3C
link, so they cannot establish the delegate type. The bounded original reader
remains disabled while the owner's computer is busy. This metadata narrows
implementation priority; it adds no animated crowd or original observation.
Private evidence: local/handoff/drafts/crowd-playback-priority141/.


### Static HLA wrapper and selected root class (G377)

The actual binary-resource path0x0064A730 checks userdata hla and invokes
0x0076D650, forwarding to the embedded loader context and0x0076D520.
That reader constructs an object via0x00ACE360, stores the object and its+8
interface at data+0x78/+0x7C. Consequently the selector's interface+0x18 means
object+0x20, not object+0x18. The latter field contains the wrapper created by
0x00ACEB80. Its delegate+4 starts null.

One actual configuration path calls0x00AD4CE0, requiring HighLevelAnimation,
iterating AnimSelectionTree and installing the result of0x00AD4780. The other
calls0x00AD4CB0/0x00AD4510. The two builders select the same Factor/Anim/Random
constructors. The XML builder uses exact names through a four-entry static map;
it does not infer a class from the resource alias. The purchased tree has one
Factor root. Constructor0x00AD5250 installs0x00D3A5E4, whose+8 is0x00B76F10.
This identifies a concrete evaluator for that successfully parsed tree without
a live pointer snapshot; it does not yet port its selection behavior.

Manager+0x3C versus the embedded loader-context ownership, selected configuration,
load success, later delegate mutation and actual callback execution remain
qualified. Clock, initial actor locals and rendering are separate open joins.
No original access or new Ghidra process was needed. Private evidence:
local/handoff/drafts/crowd-hla-constructor147/, crowd-hla-wrapper148/ and
crowd-selector-classes149/.


## Categorical selector and actual actor inputs (G380)

Source-only continuation closes the selected Factor evaluator without a live
original snapshot. At0xAD61A0 each supplied categorical index becomes one-hot
weights (one1.0 lane, all others0.0). Factor callback0xB76F10 visits nonnull
positive children in source order: no eligible child selects the declared
fallback and sets its flag; one recurses; several produce an ordered aggregate.
Anim callback0xB77240 returns itself. Its0xAD5440 list append stores that leaf
at the list node's+8, and the caller consumes the resolved raw-animation index
at leaf+0x1C. Aggregate flattening0xB76D50 preserves child order without consulting
weights in that particular callback. These facts do not imply renderer blending
or a general instruction to discard weights in other interfaces.

Random callback0xB76EB0 uses CRT rand()%child_count for its three registered
modes. The purchased HLA has80 Random nodes:45 empty and35 nonempty. Empty
Random becomes Empty/null before distribution parsing. Native global RNG seed,
shared call ordering and later actor updates are not recovered by this fact.

Registration0x76D520 ->0xACDD00 connects six definition/vocabulary records at
0xCF5A28 with name map0xE4CA4C. The actual wrapper and XML Factor-name lookup
use that same table, so the five writer lanes can be named without proximity
inference: actor+0x144 Player Performance(16),+0x150 Type(27),+0x14C Prop(35),
+0x154 Sex(2),+0x158 Set(2). Rig Type is descriptor0(2), omitted by those five
writes. Fresh0xAD4C20 ->0xA8D700 initialization gives it two zero weights;
absence therefore follows the declared Factor default in that fresh setup.
This is not proof that no later writer can change it; never force3D as a native
runtime fact merely because the desired visual is a skinned model.

The source of four categories is also concrete:0x759B10 parses animSelector
attributes type/gender/animSet/prop into+0x20/+0x24/+0x28/+0x2C. The selected
instanceMap+0x3C points to that selector (not the crowdDef itself).0x76EA20
copies those values through a setup record, and0x75D630 writes actor Type/Sex/
Set/Prop. Missing selector supplies zeros. All27 purchased selector records
match the recovered vocabularies. Performance uses a separate setup policy
with literals1/2/3/4; remaining gates/thresholds/later writers are qualified.
Actor+0x148 receives rand&3 and is not another selector factor.

### Shared bounded Rust projection and the real-asset failure

`grid_tools::crowd_selection::Library` reuses the existing binary XML Document.
It preserves ordered raw-animation records and duplicate ordinals, parses
Factor/Anim/Random/Empty, and accepts explicit named categories plus a caller-
owned random draw. It implements the categorical projection, not the full
multi-positive weighted interface. Game-provider override, invalid defaults,
unknown schema and unresolved/ambiguous unique-ordinal admission refuse.
Consumed public Document ranges are checked; depth32 and16384-node budgets
bound malformed/cyclic caller-built inputs. This is safer authored admission,
not original corrupt-resource pointer behavior.

The first12 tests and Clippy passed, but the first actual Rust HLA run refused
"factor branch must contain one node". The pinned84772-byte purchased file
SHA b466797fd2eabc049c846ee79c56c88495e95e572e12f1cc9a8aeb961076b3af
contains227 FactorValue wrappers:219 with one child and8 childless. Existing
0xA67DF0/0xA67800 child-view access plus0xAD4780 construction show the empty
view becomes null/Empty. The reader now accepts zero children as Empty, one as
its parsed child, and refuses more than one; null admission consumes budget.
This fixes the shared schema rule rather than special-casing those eight labels.
A13th regression covers null selection/default/budget and multi-child refusal.

Current13 tests, selected Clippy, probe release and actual purchased catalogue
run pass. The catalogue is184 records/182 distinct names, with two ambiguous
pairs retained. Four explicitly authored3D/M/F standing/seated input examples
resolve unique ordinals183/177/175/176. They are diagnostic inputs, not observed
native actor state. `grid-crowd-selection` is CPU-only and bounds its opened
source read to16MiB; it uses this public Library rather than a second parser.

This does not animate the crowd. Native clock/range ownership, complete live
input evolution, clip-resource binding, prior locals, Delta/mirroring, general
palette/skinning, renderer integration and distance variants remain separate.
The old narrow rig visual is not promoted by parser compatibility. Actual
failed/passing receipts: local/graphics/crowd-selection01/. Static packets:
local/handoff/drafts/crowd-factor-evaluation150/, crowd-selection-mvp151/152/,
crowd-factor-inputs153/, crowd-actor-inputs154/ and crowd-null-factor158/.


## General explicit-coordinate actor diagnostic (source integration)

The selected-source-control/selected-source-pose modes now connect the shared
categorical Library to the existing crowd preview renderer. Five explicit CLI
values select source context, group/map/placement, skin/modifier and variant/
colourSet, plus bank coordinate, diagnostic Performance and caller-owned draw.
There is no route/car/sex/23-joint whitelist or source selection default. Legacy
modes remain controls. Partial/ambiguous source identities, nonzero textureShift
low byte and unresolved mirroring refuse; a bank miss never selects another bank.

The actual template supplies its geometry resource and dataset hla bank. The
selected raw nameId is matched uniquely to the actual NeAnimClip.id in that bank;
this direct diagnostic binding is source-informed, but is not the still-unclosed
native animation-data+0x80 insertion path. The pose helper retains actual named
hierarchy, ordered skin palette/inverse binds, all four source influences and
modifier geometry. Counts are dynamic within explicit diagnostic128-node/joint
safety caps. Existing skin/mesh readers provide source validation. Exact selected
shader sampler bindings and texture-object IDs supply real diffuse/tint images;
source variant colours feed the existing preview material.

Control and Pose read the same clip/source/material. Control uses explicitly
chosen saved source locals; Pose samples named channels at the caller's finite
bank coordinate with an authored absolute-local policy. Both use the same
Prepared/install/mesh/material path and authored yaw/foot anchoring. This is a
selected-modifier diagnostic, not normal populated animated crowds, source LOD,
orientation, Delta/reference reset, native RNG, or wall-clock playback parity.
Baseline DLAA is refused before preparation because it changes actual MSAA to
Off while this existing preview requires MSAA4; the actual component assertion
remains. No ordinary lighting/material/default policy changes are included.

Prepared CPU checks distinguish CLI-value admission, actual six dataset-selected
bank skin/material imports, and one full selected Control/Pose preparation. The
actual Donington maleVariant0 is cr_male_2.pssg, not the similarly named older
census file cr_male.pssg. These are representative data fixtures, not production
whitelists. Compilation, actual CPU receipts and paired rendered acceptance must
be recorded by the integrating run; source preparation alone is not a pass.
Private integration/review/provenance: local/handoff/drafts/crowd-selected-cli178/,
crowd-cli-review179/ and crowd-source-stage180/.

### Native Delta and time boundary

The installed rawAnim schema retains Delta as copied text at field9, rather than
parsing a pose operator. Source constructor0x00B72470 ->0x00B722D0 builds the packed
field offsets; append0x00B726C0 stores each row as {data, table+8}. This closes the
primary-row/proxy association: selected-state transition tests use actual
transitionOutAnim/transitionInAnim strings; the range helper's optional byte is
headlookat, not Delta or playback speed. Delta's later runtime consumer remains
unverified. Literal-reference absence alone does not prove editor-only metadata.

The known clip dispatcher passes mapped bank time unchanged to packet evaluation;
0x00AC70A0 selects integer binding-array blocks and is not a time converter.
Task helper0x008BA1F0 only capacity-checks and copies the0x28 registration record.
It supplies neither a callback invocation nor clock units: zero registration
period is scheduling metadata. The exact missing join is execution of that
scheduler+0x30 phase5 Plugin update record -> owner.virtual+4/0x008841A0 and the
producer/transforms of its supplied double pointer. Source reference/reset history
remains separate. No guessed seconds/FPS/phase policy is needed for the explicit
coordinate diagnostic, and none is claimed. Bounded evidence: private
crowd-clock-delta169/, crowd-proxy-fields170/, crowd-delta-boundary171/ and
crowd-clock-leaf181/ packets.

### Malformed saved normal stream in actual crowd geometry

The purchased six-bank CPU test exposed a valid referenced crowd mesh whose saved normal stream contains NaNs. In cr_female.pssg, modifier !b_f_LOD01 selects source !U: all542 vertices are referenced by2274 indices, and normals at vertices0,1,2,15 contain nonfinite words. Position, influence and UV counts match; the affected vertices participate in nondegenerate triangles. Skipping the modifier or vertices would discard real geometry.

The independently authored pose adapter now follows the existing renderer policy: a complete finite saved normal stream is retained bit-for-bit; an absent/nonfinite stream is reconstructed as a whole through Bevy compute_smooth_normals from checked positions/triangle indices. Raw saved normals remain separate for diagnostics. Finite zero normals produced for degenerate or cancelling geometry propagate as zero only when the input normal itself is zero; a nonzero normal cancelled by skinning still refuses. No arbitrary direction is invented. The exact source reader remains unchanged; this is an authored render adaptation, not proof of the original repair policy. Raw proof and source/library hashes: local/handoff/drafts/crowd-normal-repair183/RAW_PROOF.json. Actual regressions and render results are recorded in G383.

### G383 integrating verification

The actual default-feature run passes61 crowd CPU regressions, including30 modifier instances across six dataset-selected resource banks after the shared normal repair, and the required734-test package gate/Clippy/release/Washington render. A matched1920x1080 offscreen pair then imports the same786-vertex/3468-index modifier and material through Control/Pose modes. Saved locals produce a standing T-pose; selected clip f_gs_s1_id_01 at explicitly supplied bank coordinate2 produces a coherent seated pose with crossed legs and hands on the knee. The73,974 changed RGB pixels lie entirely inside the actor ROI; background pixels are byte-identical. Both child processes complete and reap with exit0. Exact provenance, failed attempts and tool versions are retained in G383 and local/handoff/drafts/crowd-visual-review186/. This proves the bounded static clip-to-skin-to-render path, not native clock/reference/Delta, all actor modifiers per placement, full population, flashes or sound. Feet/seat contact are partially occluded and source orientation remains authored.

### Installed race population coverage

The installed corpus contains 92 race layouts with a standing-crowd file.
Every one resolves its source dataset and regional billboard atlas. The
current static producer accepts 1,290,320 standing placement records across
those layouts. Its largest single route accepts 29,922. The ordinary
Le Mans transition race emitted 18,733 standing placements on its current
layout. The three regional CPU fixtures and the matched runtime examples in
G384 exercise the production consumer.

The initial catalogue audit identified 876 standing race records outside the
G388 adapter. The G393 section below covers 690 of those records. Of those, 826 are course officials without a billboard
stance and 50 have the absent instance-set definition ma_fl on Nürburgring
and Spa. The separate moving payloads contain 181 race records, including
115 walking spectators. The moving population is described below. The closest
source actors use the existing camera budget and the other admitted
spectators use route billboards. Five frontend garage placement files were
audited separately. Counts, routes and exact omissions are retained in
local/handoff/drafts/crowd-installed-coverage01/inventory.json.

### Moving spectators and marshals in ordinary races

The checked placement decoder preserves the complete file arrays. Across 97
installed placement files it reads 201 moving records, 4,231 position keys and
2,803 yaw keys. Ordinary race layouts supply 115 walking spectators and 66
marshals. Each seven-word header identifies the placement cell and absolute
position/yaw offsets with repeated counts. The native consumer caps each channel
at 100 keys. Four Spa routes contain a 101-position-key actor, so the format
reader keeps that key and the runtime sampling applies the native cap.

The original rebases the arrays at 0x00764340 and copies the bounded channels at
0x00769D50. It loads the selector timeScale at 0x00759B10 and initializes rate,
time and cursors via 0x00955060 and 0x00986930. The update at 0x00760820 advances
signed delta times rate and wraps strictly beyond the greater channel end.
0x00757320 linearly interpolates position and follows the shortest degree yaw
arc. 0x00750D90 writes XYZ and packs -cos(yaw) low and +sin(yaw) high. The
purchased spectator rate is 0.547 and the marshal rate is 0.33.

Which way a walker faces: that pair is the body's X axis in world XZ, as for a
standing person, and 0x0075DF70 completes the matrix with the Z axis
`(-z, x)`, here `(-sin, 0, -cos)`. The skins face their local +Z (hands, hips
and toes of every installed walking clip), so a walker with yaw 0 faces world
-Z: half a turn from a plain rotation by the yaw. The paths agree. All 201
installed walkers move towards -Z of their yaw for at least 98.9% of the way,
leaving out the jump of Detroit's walkers back to their start. Until 26
December 2026 the port took the skins to face -Z and turned them by the yaw
alone, so every walker went backwards, in the races and in the garages.
`Walker::place` now stores the pair as the original does and `facing` reads
it, the one function for standing people, walkers and flag marshals.

The rate belongs to the path only. 0x00760820 multiplies it into the path's
time; the animation job 0x0076D420 passes one time step to every actor, and
0x0074F720 and 0x00ACAC50 add it unscaled to the clip. The data agree: a
walking spectator gets on at 1.65 * 0.547 = 0.90 m/s and the planted foot goes
back at 0.72 to 0.93 m/s in the clip's own time. The port had slowed the clip
by the rate too, so the feet slid at half speed. The marshals' clips step at
0.82 m/s for a way of 0.55 m/s: they slide in the original as well.

Walkers have sizes of their own, like everyone else ([rule](GARAGE_WORLD.md#people-row-692),
row 817). `Walker::size` holds the draw and scales the body about its feet.

The race renderer resolves each walker through the route animation data. It
uses the HLA Base Idle branch and its two source walking clips for each role.
The source-rig check found all 30 named targets in each of the seven selected
skins. A stable clip choice and the displayed race/replay clock provide
repeatable restart, pause, and replay behavior. The original advances selected
actors by delta. Exact native cull re-entry time, initial skeletal phase and
random draw state remain unverified. The shared near-actor budget selects
visible walkers and standing models. The renderer still displays standing
source records when a moving payload cannot be decoded.

Matched ordinary-race captures exercise Milan route 0 and Yokohama Docks route
0. The Milan lifecycle run records real menu restart, two replay entries,
return to the race and visible source walkers. See G388 for checks, limitations
and private evidence.

### Standing course officials without props

G393 loads the installed standing skin when its source definition has a
resolved skin and an explicit Prop None selector, with no billboard stance
or named action. The 690 corresponding placements span 56 ordinary race
layouts on 11 tracks. The source marshall skin and its palettes use the
normal near-actor material path. The generic no-prop case bakes one chosen
idle from the authored Base Idle selector. There is no viewer-specific
crowd profile or route whitelist.

The sample budget keeps moving source clips first, then the standing
skin-only clip, then optional upgrades from a standing billboard. The
existing maximum of 64 drawn near bodies is shared. The shown time follows
the displayed race and replay clock. The renderer may choose deterministic
motion and palette states where original RNG or cull re-entry is unobserved.

The installed type-definitions file has no ma_fl instance set. The source
0x00771370 lookup is case-insensitive and returns -1 for that unresolved
role. The 0x00769D50 standing loader skips its 50 rows in the audited Spa
and Nürburgring layouts. The 136 defined flag roles have separate action
and prop data. See [G393](../log/G0393.md) for the paired Donington and
Detroit runtime checks and the retained source evidence.

### Authored flag roles and hand attachments

[G404](../log/G0404.md) adds the authored Start, Danger and Finish bodies
to the normal source-driven crowd path. Placements and skins follow the
track definition. Actual green, local yellow and chequered events trigger
the corresponding action. The source rigid rod follows the animated hand.
The live and replay actor budget is shared with other near bodies. Cue,
admission history and displayed tick drive historical phase selection, with
authored idle when the retained prefix cannot reconstruct a pose.

Matched Donington and Jarama driving captures show the Start and Danger
poses advance on the actual recorded events. The Jarama control also
visibly isolates the raised rod. The exact original cloth solver and its
initialization, rewind and cull re-entry still need runtime reference
evidence. The available source topology joins six pins to the authored
48-vertex flag layout.

The ordinary build matches both sides of the restart boundary and two
Flashback cuts, as detailed in G404. The Jarama actor crops at ticks 958,
1041 and 1110 match the corresponding diagnostic candidate pixels.

### Hand-held flag panels

The normal crowd path resolves `cloth_prop_lg` through the organism
dataset. All three flag roles use the same 8 × 6 template, with distinct
textures. The signed edges of its 35 quads define 70 triangles. The saved
prop mesh has a different vertex order: interpreting its indices as cloth
indices produces only 42 legal cell triangles. Use the template's own
topology, links and both UV sets.

The two helpers move with the sampled hand. The first gives the origin;
the second gives a direction, **not** the span. The helper separation is
0.351837 m against the template's 0.500296 m. The endpoint calculation
(0x757980) preserves the latter. The target loop (0x7653F0) interpolates
six points from the first to the adjusted second, starting at index 7
and advancing by width. Only this edge follows the rod rigidly.

The port runs the track particle solver in the stationary, yaw-only body
frame. Each solve samples the scene wind at the previous position of
particle zero, the free corner opposite pin 7. Transform that point to
world space for the query, then rotate velocity back into the body
frame. [One-step predictions](SOURCE_VEGETATION.md#predicting-the-next-cloth-upload)
compare this with sampling at the rod and test passing vehicles.
The rod owns the simulation state, while the
two-sided mesh is a sibling: attaching the mesh to the rod would move
free particles a second time. Culling the body releases both children.
With cloth off the body and rod still use their ordinary pose selection.

The starting side is inferred from the authored simulation node. The
displayed actor clock supplies elapsed time. Advance once with the
preceding pose, cap integration at 50 ms, then apply the current pose
to the draw as described below. A pause holds state. On admission,
restart, switching replay, backwards time or a gap over 100 ms the panel
starts afresh at the current hand. Those resets are port choices;
native eligibility timing and historical solver state remain open.

The shared idle pose is a single spectator frame with the hand at rest.
Displaying the prop in that pose put cloth behind the body before a cue.
Show the rod and panel from the entry transition through the exit
transition. Returning to idle hides the rod and releases the panel mesh;
the next cue initializes a new fold at the current hand. This is a
presentation decision, not a reconstruction of native duty flags.

#### Moving hand flag alignment

The solver and the draw see different poses. Let `A` and `B` be the
preceding and current first pin positions. Rotate the preceding edge
direction onto the current one by the shortest arc `R` (identity for
dot product at least 0.99999). For the solved point `x` in column `c`,
the draw gets

`x + c / (width - 1) * (B + R(x - A) - x)`.

The free column receives no correction. The attached column follows the
hand. Keep the unadjusted positions and velocities for the next job,
and upload the **pre-step** normals without rotating them. This is the
position adjustment in 0x765630, applied to the two rendered sides in
the port. It does not require the actor to have moved in world space.

* **Call paths [D].** Wrappers 0x62D890, 0x62D8C0 and 0x62D8F0 all
  require byte 0xDB0201, a manager at +0x78 and state 3 at +0x70.
  The first two dispatch handle requests and physical targets. The
  third (disassembly) additionally tests +0x1B4 and +0xE0. It calls
  0x76A6B0, which processes the group vector via 0x764430 and runs
  0x765630 only when manager +0x416C is clear. These shared checks do
  not identify the per-attachment flags in the initial SF12 case.
* **Independent channel [O].** Use the second 48-point upload per
  display on SF08 (3890–4079) and Milan07 (4140–4360). Invert the
  proposed weighted affine map on the preceding upload, replace its
  six pins with the preceding displayed edge, then rebuild the normal
  from incident unit faces. Compare with the next upload's normals
  up to winding. During motion (>5 mm on any pin) and the following
  display, the 90th percentile angular errors are 0.033° and 0.023°
  (73 and 194 displays). Skipping the correction gives 23.49° and
  18.63°; translation alone gives 37.51° and 34.15°. A two-display
  lag gives 24.20° and 20.08°.
* **Position prediction [O].** Supply the new edge, never the new
  free points. Recover the previous two physical states, difference
  the free positions for velocity and take one capped step. With
  the same ambient and approximate vehicle field, preceding pins plus
  the draw adjustment beat a direct move to current pins on **71/71**
  SF08 and **194/194** Milan07 moving displays by free-point RMS.
  RMS over all moving free points (mm):

  | Input and output | SF08 | Milan07 |
  | --- | ---: | ---: |
  | Preceding pins, adjusted draw | 2.92 | 9.34 |
  | Same, ambient alone | 1.37 | 18.72 |
  | Current pins, direct draw | 62.13 | 57.01 |
  | Feed adjusted draw back into solver | 51.17 | 43.92 |
  | Preceding pins, unadjusted draw | 117.33 | 107.41 |
  | Three substeps, adjusted draw | 47.98 | 51.57 |

* **Accumulation check.** Across non-overlapping five-display windows,
  supply only the edge and ambient after initialization. The preceding
  pose wins on 14/14 and 37/38 windows against current pins. Fifth-step
  median free-point errors are 0.21 and 0.40 mm, but RMS is 5.96 and
  79.13 mm. Some sequences diverge substantially. These tests establish
  the order of the operations, not the exact wind history or game clock.

#### Attachment demand and consumption

The three fields tested by the cloth passes are successive stages of
crowd work, not three independently authored flag settings [D]. Offsets
below are relative to the pose plus `0x60 * attachment index`.

1. **Count (+0x33C).** On pass 0x400, 0x76AE70 builds render lists
   (0x75DF70), assigns 0x28-byte records to pose slots and processes
   random actions and recoils (0x763A30, 0x764A40). The separate
   0x75CC70 copies 0x50-byte records. In the nonempty instance path,
   0x755390 counts records whose byte +0x24 matches each attachment
   and stores that count at +0x33C. If +0x341 is clear it can use a
   neighbouring processed attachment for output. The raw count is taken
   **before** this remap. The pose's instance list and count are cleared
   at the end of the pass.
2. **Refresh (+0x340).** A nonzero count is not necessary. A change of
   more than 20 in the position vector or a direction dot product below
   0.5 in 0x769C40 → 0x7644A0 requests every attachment, then stores
   the vectors at manager +0x3700/+0x3710. Random slot transitions
   and recoil selection also set refresh bytes. 0x74FC50 tests whether
   any attachment has count or refresh; the action update
   0x7572E0 → 0x750AA0 uses that test on its cancellation path.
   0x764700 uses the same predicate when assigning enabled poses to
   animation jobs. 0x7653F0 still needs an attachment provider.
3. **Processed (+0x341).** Inside 0x764430, 0x750010 skips a pose if
   its +0x42 is clear. Otherwise, with output available, it processes
   attachments with count or refresh, sets their +0x341 and consumes
   both inputs. Unrequested attachments get +0x341 zero. With no
   output, it clears all three fields. Even a requested attachment with
   zero mesh entries can be marked processed. 0x74FD30 counts output
   bytes using *any* of the three fields. 0x765630 therefore sees a
   record of work after its request fields have been cleared. This
   marker alone does not establish a submitted or visible actor.
4. **Other gates.** Manager +0x416C also gates the cooldown update
   in 0x764FE0. Its meaning is not established by that use.

For a live comparison, sample the same group/slot **before** physical
targets and **after** output processing. A late read of zero demand
cannot distinguish a skipped pose from a consumed request.

#### Initial hand panels without a posed edge

The [SF12 drifting panels](SOURCE_VEGETATION.md#predicting-the-next-cloth-upload)
already differ from SF08 on the **first** upload. Look back from the
vehicle windows to the first paired index and vertex copies with the
same 70 triangles. Both recordings are San Francisco route 0. SF12 was
a diagnostic tree-placement run; this comparison does not isolate a
trigger for the difference.

* **Handle versus pose [D].** 0x765180 consumes a request byte at
  record +10. For an empty handle it builds the initial frame from the
  mapped standing position and packed orientation. For a live handle
  it releases it. The request is then cleared. This does not require the
  posed edge. 0x7653F0 resolves a nonnegative group, an in-range slot,
  a pose and an attachment with +0x33C or +0x340 set and a non-null
  +0x394. The separate visual pass 0x765630 needs a writable buffer
  and uses the processed marker +0x341 instead. In these offsets the
  attachment index adds a stride of 0x60 to the pose base.
* **SF12 [O].** On display 3683 both panels are flat in XZ. Particle 7
  matches the standing XYZ at byte offsets 33480 and 33508 in
  `crowd_standing.bin` bit for bit. Let `L[i]` be the authored rest
  point rotated by the placement's yaw pair truncated to half precision,
  `P` the standing position, and `c` the zero-based column. The raw
  placement `P + L[i]` misses the uploaded positions by 279 mm RMS.
  `P + L[i] - (c / 7) L[7]` misses by just 0.024 and 0.021 mm. This
  is the translation-only case of a column-weighted adjustment; it
  places the first pin at the actor origin. A straight edge in that
  upload does not establish a physical attachment.
* **Do not feed the adjustment back.** Start instead with the raw
  placement, zero velocity and no pins. One 50 ms solve using the
  moving-head field predicts display 3684 within 0.021 and 0.019 mm
  RMS over all 48 points (8.06 and 2.38 mm without wind). For displays
  3686–3704, where both prior poses follow the initial adjustment,
  median errors on the six nominal pins are 0.031 and 0.027 mm under
  free motion. The first pair is consistent with a visual correction
  applied only to output. It does not show a later detachment at the
  vehicle passage.
* **SF08 control.** The first uploads at 3778 already span 0.967 and
  0.943 m vertically. Both first pins remain at the posed positions
  through 3890. In 3781–3799 holding the six pins gives median errors
  of 0.031 and 0.029 mm on the free points, versus 3.71 and 4.27 mm
  without constraints. The draw stream does not expose the internal
  registration or slot. Check those inputs before changing admission.

#### Which hand panels reach the view

The two San Francisco starts use different camera positions. At the
first submission the standing origins have projected horizontal
coordinates of −1.61 and −1.94 in SF12, versus −0.60 and −0.63 in
SF08, where −1 is the left edge. The vertical field of view is 52° in
both. The difference persists beyond the opening display:

* Join each 48-vertex, 70-triangle draw to its buffer, byte range,
  upload and successful presentation. Both cloth vertex programs
  transform position by constants 4–7. For each clip plane, test
  whether **all** 48 vertices fail its homogeneous D3D9 inequality.
  A shared rejecting plane excludes the entire panel. No such plane
  does not prove pixel visibility: triangles can still miss the view,
  be occluded or fail depth or alpha tests.
* SF12 displays 3683–3930: **496/496** uploads lie completely left of
  the view. Ten are also below it. The two matches for the standing
  positions on display 3683 are vertex 7 of the cloth itself. None of
  the nine sampled displays from admission has a matching 32-byte
  crowd instance bound to a body or prop draw.
* SF08 displays 3778–4080: **410/605** uploads have no common rejecting
  plane. On seven sampled displays including the first, both standing
  positions match stream-one instances for `crowd_skin_skin` and
  `props_simple` within 1 cm. On the other two (3803 and 4070) both
  origins and panels are outside and no matching instances were found.
  The first camera cut takes the actors out of view, but the early
  fixed edges survive it. Losing the view is not itself a detach rule.

This supports a difference in initial pose demand. It does not show
which actor shared a pose slot or why a particular request was absent.
The drifting SF12 panels provide no visible example to reproduce.

### Local reactions to vehicle impacts

The visual trigger is a contact, not a playing sound. `0x76A620`
broadcasts the preceding frame's qualifying records with a radius of
5 m. In addition to constructing the message consumed by audio,
`0x764A40` searches cells, checks individual placement distance and
selects a recoil slot. `0x759B10` reads `numRandomAnims`,
`numRecoilInstances` and `numRecoilsPerInstance`. In the animation job
setup (`0x76EA20`), the first Danger slot follows idle and the random
actions. The unpropped selectors have 15 Danger leaves across spectators,
leaners and officials. This is separate from the flag official's race
danger action and from sustained excitement.

`crowd_recoil::Feed` owns the existing contact aggregator for all cars.
It advances once per successful driving tick, even without audio. Only the
audio consumer uses the static-wall flag to qualify a gasp. A restart
clears pending records. The visual consumer checks the strict 3D radius
against the standing placement, independent of visibility, then checks
again at display time. Thus an actor entering the view during a reaction
joins it at the shown time. A replay reads prior cues without broadcasting
new ones; a rewind drops future cues. Keep at most 16,384 starts per group
in the current scene. This history is not part of an exported replay.

The enabled standing maps request one concurrent instance and one to
four variants. One group can start a wave for all contacts on a tick.
The port holds its slot for the longest admitted clip, picks a variant by
stable placement index, blends at both ends using the ordinary action
envelope and resumes the normal timeline. These are port choices; native
random order, release and interruption times have not been verified.
Walking actors, seated groups with zero slots, distant cards and flag
actions do not take standing reaction poses.

The pose budget is tight on some layouts. For example Milan route 0
already uses 312,500 of 320,000 regular vertices. Baking a full vertex
sequence for every reaction could displace a whole actor type. Retain
joint matrices instead. Reserve one streamed mesh per admitted variant
and detail level after the ordinary actors and flag clips. All levels must
agree on clip ordinals. Admit the first variant across groups before
spending spare space on additional variants. Skin only when a visible
actor needs a different sample; actors showing it share the same mesh.

### Native cloth solver tap

Static inspection joins the allocated wrapper to the exact solver through
0xAD3EE0, which stores the solver at wrapper +0 and links that wrapper to
group +0x1C. The known pin writer 0xB686E0 stores the supplied vector at
particle +0x20. In the solver kernel 0xB6DFC0 a binary32 input at [EBP+8]
is passed to worker 0xB6A8B0 and its siblings. The worker indexes the same
particle array and writes the vector at particle +0. Sample both fields
and the adjacent +0x10 and +0x30 vectors at the actual solver entry and
return. The ordinary marshal dispatch and effective runtime timing still
await reference capture.

#### Jarama: normal timing across two buffer pairs

The retained graphics trace for PID 30836 contains three successive
uploads on pairs A, B and A. Each has 336 vertices at stride 32 and
480 triangles. The actual INDEX16 data partitions the draw into eight
disjoint 42-vertex groups with the same local triangle order. Compare
the second float3 of each vertex with normals computed from those
triangles. For each face use the unit cross product in reverse render
winding, then normalize the sum of incident unit faces at each vertex.

| Frame | Next successful Present | Changed XYZ | Changed normals | Peak error, previous free vertices + current pins | Peak error, current XYZ |
|---|---:|---:|---:|---:|---:|
| 5934 (rest) | 47295550 | — | — | 3.77e−7 | 3.77e−7 |
| 5935 | 47317377 | 336 | 96 | 3.77e−7 | 0.698 |
| 5936 | 47339206 | 312 | 336 | 7.44e−7 | 0.978 |

Errors are maximum absolute component differences, rounded up. At
rest both inputs use the first upload. On 5935 the 24 pin positions
change. Exactly the 12 vertices per group belonging to a triangle
incident on a pin change their normal bytes. Keeping the old pins
raises the peak error to 0.01369. On 5936 all 24 pins stay fixed and
all 312 free vertices move. Area-weighted face sums give errors above
0.56 on all three frames. The last eight bytes of each vertex remain
unchanged.

This independently checks the **pre-integration** normal timing used
in `route_cloth_motion.rs`. A first-move vertex buffer carries new
positions but its normals still describe the input pose with the pins
updated. Use both fields when checking the first solve. The positions
of the pins here come from the output buffer; these frames alone do
not identify the CPU attachment writer, job, or publication epoch.

**First gate versus first worker.** The retained poll summary agrees
with the distance and cone tests on all nine listed samples. Using
the previous poll's view instead disagrees at Jarama epochs 2, 30 and
63 and Le Mans epoch 2. A poll is not a publication clock. A single
run must identify the first observed gate even if it is held, then
the first admitted job and its own gate. For a publication with no
new view, the consumed view comes from the most recent completed view
store while the wind comes from the latest completed publication.
Synthetic range and cone holds check these cases; neither supplies
the missing native worker record.

**Velocity consistency.** The draw join can succeed even for an impossible
velocity history. In the synthetic capture the 39 free particles move while
every output velocity is zero at a 50 ms kernel step. Check each whole XYZ
triple against `pos_in + kernel_dt * vel_out` in binary32. After extension
limiting the port recomputes velocity for corrected particles only when
`kernel_dt > 0.01`, so also check the reverse quotient on those long steps.
Treat a match to either relation as consistency, not identification of which
particles were corrected. Check zero pin velocities separately: the pins can
move to new attachment positions. At or below the threshold the two poses
alone do not establish the velocity after limiting.

**Jarama marker control (16 December, case 40).** The BMW 320si
reached the race HUD on the Grand Prix circuit with a script that sent
only its process ID. The attachment was still live at HUD time 00:32.69.
The 12 menu commands matched case 29. The final confirmation lasted
172 ms, with 5.371107 s from the menu receipt to key release, 6.107 ms
early. Both the pre-run copy and the restored profile matched all 19
files. No matching application failure was recorded. This separates
executing a script from the device discovery used in case 37. It does
not isolate the cause of that crash or observe a cloth step.

**Case 41 stopped at the title screen.** A first reservation expired
before launch because the wrapper basename did not match the starter.
With the registered basename and identical wrapper bytes, PID 50320
received two 172 ms confirmations. The expected main-menu capture and
subsequent previews still showed the title. Review stopped there. No
race-ready receipt, device observation or solver sample was produced.
After the 330 s menu deadline one generated hardware-information file
differed from its snapshot. The differing copy was retained and the
original restored after process exit. The independent recheck matched
19/19 files at 165 Hz, with no matching application failure. This was
a menu failure, not evidence about the cloth solver.

**Cases 42 and 43 (16 December).** The first launch (PID 35388)
missed the 65 s input-idle check. No command was sent and no observer
was attached. The next launch (PID 24428) reached the reviewed BMW
320si / Jarama Grand Prix confirmation, received all 12 commands and
reported the existing menu device. Both restored profiles matched
19/19 files at 165 Hz.

On thread 11820 the first site was the device load before `Present`
at `0x00A9DE1C`. The observer checked the display wrapper's vtable
`0x00D34B78` and read device `0x0EE732C0` from the wrapper at +0x1DC.
This identifies the device, not a successful race `Present`. The same
thread then reported a null read at `0x0072ADCE`, the second dispatch
site from [F1340](../log/F1340.md). Windows Application Error 49482
agrees on the module offset. It was recorded 0.629 s after the arm
receipt was written, 0.145 s after the final key-up log was written.
These are file and event times, not instruction timings. The full
observer sent no actor, target gate or ledger. All six completion
counters were zero. Case 43 is not a matched timing control: the
key-up log was written 2.349 s after the menu observation, outside
the 5.377 ± 0.150 s control interval.

The same fault in the device-only control and its absence with the
PID-only marker motivate changing how the graphics device is observed.
Neither establishes which callback failed. A useful comparison is the
public API creation and first successful presentation used in
[F1335](../log/F1335.md), with the later gate observer. The startup
device and both race buffer pairs still have to join within one process.

Case 44 (PID 44168) reached that public API boundary. Message 2
created the parent API object, 3 reported device creation and 5
reported a successful boot `Present` on the same device. The
separate launcher rejected its process check before registering the
window. All saved session fields pass when checked offline against
the expected process path, but the live path at that instant was
not recorded. The session file precedes process resume; an early
path lookup is one possible explanation. No input was sent. The
330 s menu deadline expired without a race.

Case 45 (PID 24048) checked the PID and creation time first and
required a fresh process path and executable hash after input idle.
Neither input idle nor a successful boot presentation arrived within
135 s. Only the first API creation was recorded. No input was sent.
The profile snapshot was retained because the game was still exiting.
After exit, the only changed file was the generated hardware report;
restoring it from the verified snapshot returned all 19 files to
their original hashes. Both runs ended at 165 Hz without a Windows
Application Error for the game. Neither measured a cloth update.

Case 46 (PID 37956) reached the race loading path. The six reviewed
screens selected Touring Cars, BMW 320si, Jarama Grand Prix. The
successful boot `Present` (message 5, device `0x0FB4E5E0`) preceded
arming on that device. The final key-up was 5.3746111 s after the
menu observation, 2.603 ms early within the allowed interval. The
pulse itself measured **171 ms** instead of the required 172 ms,
so the independent timing check rejected the run.

The macro requested 165 ms for each of the 48 commands in cases
34, 36, 40 and 46. It measures the interval with `A_TickCount`
from before key-down until after key release. All four runs included
171 ms readings; the three controls each ended at 172 ms. The
observed 171, 172 and 187 ms values are compatible with rounding a
coarse clock. The logs do not establish its resolution or show
that a one-millisecond difference caused a crash.

The scene and view publication numbers both read 1884, followed
by the actor's first observation at 1890 and the gate at 1892 on
thread 41152. This gate was **frozen**, with the branch taken.
The last message, on a different thread (11628), reported a null
instruction pointer. Windows Application Error 49521 also reported
an access violation at offset zero in an unknown module. The
message counters were three publications, two returned steps, one
identified vertex write and zero matched index writers, retained
draws or tracked presentations. The active
step at 1910 still reported zero workers. These counts do not
identify the cause of the crash or prove a completed solver call.
There was no final ledger or buffer hash. The archive's PID 30836
cannot supply the missing part of this run.

The last first-site message was at `0x00AB7DA2` in the world
step, on thread 41152. The recorder emits that message **before**
checking the job mode and membership of the target solver. A hit
there is not a dispatch receipt. It appends a step only at group
return, after the gate check. Ordinal 3 would be the next entry
after two completed returns. The fault message has no active ordinal
and does not include either returned step's worker list.

The graphics counters advance at different points. The first
identified vertex write requires a full pin-matching upload and
successful `Unlock`. An index `Unlock` caches a writer locally;
the recorder adds it to `indexUploads` only when a matching
indexed draw consumes it. It adds pending draws to `draws` at
`Present` return. A zero index counter thus leaves open whether
an index upload had already succeeded. Record successful buffer
unlocks separately from consumption, plus the active ordinal and
the target job match, before using a partial trace to localize a
failure.

In cases 18–22, 25 and 43, the fault thread had already appeared
in at least one first-site message within that same process. In
46 the ten first-site messages were split between threads 26876
and 41152. None was on 11628. The six boot messages did not record
thread IDs, so they cannot identify 11628 as a graphics or worker
thread. First-site records are sparse; absence is not evidence that
the thread never entered a particular subsystem.

Compare the sparse stream orders by assigning each thread a local
number on its first appearance. Cases 22 and 46 agree for the first
ten messages: five matching sites on the first thread, three on the
second, actor discovery, then the same ninth site on the second
thread. Case 22 next reports a fault on the second thread. Case 46
instead reports the frozen gate, another site and a fault on a third
thread. Its first gate (1892) differs from the active gate reported
at the fault (1910). Neither record links the lone vertex write to
one of those gates. This bounds the observed divergence, not the
execution order of unobserved work or the cause of the crash.

The archived Windows Error Reporting records agree with the
application events on both PID and process creation FILETIME for
cases 37, 43 and 46. Cases 37 and 43 have the same report bucket
and executable offset. Case 46 has a different bucket and a stack
hash, with no application module at the reported null address.
The Windows reporting thread is not a witness for the game thread.
The case 46 report time is 9.713 s after the final command log write;
the observer reports process termination 17.946 s after that write.
Neither timestamp is a solver event.

All three reports list 114 loaded images. Ignoring list order and
case, 113 paths match exactly. The remaining entry is the same
observer DLL basename in a different directory in each run. None
of these three archives includes a companion dump. The inventories
therefore do not identify a module unique to the new failure, and
matching filenames do not establish matching loaded bytes or code
paths.

Across the 48 pinned command logs, the eight 171 ms readings have
file creation-to-last-write intervals of 163.481–177.875 ms.
The 37 readings of 172 ms span 165.683–568.285 ms. These intervals
include logging and scheduling. They overlap and cannot recover the
duration of key contact. Case 46 still fails the 172 ms check.

**Checking the counters with recorded uploads (17 December).**
The three archived frames from PID 30836 each unlock the index
buffer before locking the vertex buffer. Replay the six recorded
payloads through the existing JavaScript callbacks in an isolated
interpreter. The harness supplies mock devices, buffer creation,
thread IDs and method returns. It uses the two recorded buffer
pairs in A/B/A order, four draws per frame and one presentation
after each group. This exercises the recorder without launching
the game or observing the native scheduler.

Immediately before the first draw the original counters read one
vertex write, zero index writers, zero draws and zero presentations.
Two successful unlocks have already happened. This reproduces the
four graphics counts from case 46, but other histories can also
produce them. In particular it cannot establish that case 46
completed its index upload.

The diagnostic draft records the latest successful pin-matched VB
and complete in-range IB unlock independently of consumption. It
also records the active step ordinal, target job match, worker
entry and worker return separately, and labels a thread only by
events actually observed on it. It adds no sequence numbers. The
old and diagnostic ledgers match on this replay and six negative
controls. A synthetic worker exercise separates the job match
from kernel entry and rejects a different return thread or job.

**Graphics-only control, case 48 (17 December).** The boot device
`0x0B649F00` in PID 28520 also presented the two race uploads.
The graphics observer ran without the scheduler observer. The
confirmation ended at 172 ms, 5.358251 s after readiness. All 19
profile files matched after exit, at 165 Hz, with no matching
application failure. The following event numbers belong to the
race recorder, separate from the boot messages:

| Pair | IB unlock | VB unlock | Indexed draws | Successful Present | VB SHA-256 prefix |
|---|---:|---:|---|---:|---|
| A | 5 | 7 | 8–11 | 12 | `50295621` |
| B | 14 | 16 | 17–20 | 21 | `1eb0d680` |

Both distinct 2,880-byte index buffers contained the same 1,440
indices (`93b5ce2c…`). In seven groups all 42 positions moved,
including the three pins. In each of those groups exactly the
12 normals on triangles touching the pins changed. The eighth
group stayed still. Reconstructing the second upload from the
first one's free vertices and the second one's pins matches all
336 normals within 3.77e−7 per component. Using only the first
positions gives a peak error of 0.01318, only the second 0.33607.
The trailing eight bytes of each vertex stayed unchanged.

The first VB matches the archived PID 30836 byte for byte. The
second differs in 315 positions and 12 normals. The calculation
above uses only PID 28520. It confirms the normal timing and both
graphics paths, but gives no CPU publication, job or solver event.
A successful run with this observer alone cannot identify the
cause of the case 46 crash. The next comparison needs the same
graphics records with individually attributable CPU events.

#### Jarama: group boundaries and the first moving upload

Case 51 followed one BMW 320si / Jarama GP launch through four group
returns and two successful race presentations. The camera test predicts
both holds (distances 347.30 and 346.09 m) and both advances (102.02 m,
cosine 0.9784). The consumed view matches its publication on every step.
Position and velocity bytes at each return equal the next call's inputs.

| Group step | Publication | Gate | Return | State | Wind at gate matches publication |
|---|---:|---:|---:|---|---|
| 1 | 1916 | 1924 | 1925 | Held | No |
| 2 | 1929 | 1931 | 1932 | Held | Yes |
| 3 | 1936 | 1942 | 1943 | Moving | Yes |
| 4 | 1952 | 1958 | 1959 | Moving | Yes |

The original all-step check **fails**. The first publication returned
five nonzero wind offsets. At the first gate all five were zero, and
the second publication started from those same zero bytes. The actor
was first identified at 1922. The address of the wind object is the
same throughout, but the intervening writer was not observed. Each
following publication starts with the preceding gate's wind. Its
wind delta equals the preceding group delta, not the current one.

| Upload | IB unlock | VB unlock | Draws | Present | First 42 positions |
|---|---:|---:|---|---:|---|
| A | 1938 | 1940 | 1944–1947 | 1948 | Rest, `6e45e9bc…` |
| B | 1954 | 1956 | 1960–1963 | 1964 | Step 3 output, `8b22c517…` |

Both pairs use distinct buffers on device `0x0F85D540`. Their VB
hashes start `50295621` and `af7e7584`; both IB hashes start `93b5ce2c`.
The first moving group returns **after** upload A and **before** its
draws. Its coordinates appear byte for byte in upload B. The next
group also returns before B's draws. Using the last CPU return before
the draw instead of the last one before the upload would misidentify
both generations.

Across the two uploads 294 positions and 84 normals change. Previous
free vertices with current pins reproduce all 336 normals within
3.77e−7 per component; using the integrated positions gives 0.33832.
For the first actor, the observed **group** delta gives 37/39 and
39/39 consistent free velocity triples. The preceding wind delta gives
zero each time. This recording does not include job dispatch or solver
entry and return. Neither the group delta nor the matching uploads
establish a complete solver cycle.

#### Jarama: velocity after the extension limit

The two missed triples in step 3 are particles 6 and 41. The difference
in reconstructed Y is one binary32 step in each case. The reference
extension pass `0x00B6B0D0` marks corrected particles in scratch at
`+0xC0` (stride `0xD0`). For a delta above 0.01 s, `0x00B6B4A0`
recomputes their velocity from the final position and the position
at scratch `+0xA0`. It stores the result at particle `+0x10`, stride
`0x60`. The later `0x00B6DD10` has separate particle-type and solver
flag checks; the recording does not establish which of those paths ran.

The recomputation uses `a = RCPPS(dt)`, `p = a * (end - start)` and
`v = p + (1 - a * dt) * p`, rounding after each operation. Using the
measured table from `grid-world/src/sse_approx.rs` with the recorded
group delta gives both missing triples exactly. Division, multiplying
by the rounded inverse and multiplying by the unrefined seed each
match neither. Refining the inverse before multiplying matches only 6.

| Group step | Integration only | Correction only | Both | Neither |
|---|---:|---:|---:|---:|
| 3 | 15 | 2 | 22 | 0 |
| 4 | 7 | 0 | 32 | 0 |

Each comparison uses one operation sequence across all three components
of a free particle. With the preceding wind delta all 39 triples fail
on each step. The two rows establish consistency, not which individual
correction flags were set. No kernel argument or flag was recorded.

#### Jarama: dispatch without a worker record

Case 52 added dispatch observation to the group-only control. Its
first held gate was 1936. The last completed publication was 1948;
the most recent successful matching IB and VB unlocks were 1950 and
1952. Group 3 entered at 1953. Its gate at 1954 was open. At 1955
the job passed the mode-8, single-substep and solver-list tests on
the same thread. These are observations before the submission call
returns. They establish the job selected for submission, not acceptance
by the scheduler or execution by a particular worker.

The static job runner `0x00B6E550` switches on job `+0x14`. In mode
8 it walks the solver list from job `+0x0C` via solver `+0x2C`. It
calls `0x00B6DFC0` for each substep, with the delta from job `+0x3C`
and the count at `+0x30`. The return site `0x00B6E66B` is inside this
loop. Case 52 did not record entry into the job runner. A different
thread faulted with no reported role. No group-3 return or successful
race Present was recorded. The failure occurred with both kernel
observations disabled; this rules out a requirement for those two
observations to reproduce a fault, not a particular cause.

Case 53 retained the direct submission observation alone alongside
the group and graphics control. Job-runner and kernel observations
were absent. The first held gate was 1944. The last view and wind
publication was 1956. The latest valid IB and pin-matching VB unlocks
were 1958 and 1960. Group 3 entered at 1961, reached an open gate at
1962 and matched a job at 1963. The last of four successful draws at
1967 names those two unlocks. A successful race Present followed at
1968, while group 3 was still active. The buffers were written before
that group entered and cannot witness its result. The subsequent
fault on a fourth thread has a different exception code from case 52.
There is no full ledger or hash of either buffer in this run.

#### Jarama: job execution and kernel return before a fault

Case 54 observed the job runner rather than the queue call. The
recorder's `dispatch` field now means runner entry. The first visits
to the three worker sites were on thread 19040, before applying the
actor checks. Those visits do not identify the target. For the
selected solver the fault snapshot identifies thread 32932 for all
three events: mode-8 job entry 1919, kernel entry 1920 and return to
the job loop 1921. The job identities and call stamps agree. The
group thread was 3576, with an open gate at 1918.

The worker faulted with that return site as its last recorded
observation. This does not identify the cause of the fault. The
partial record retains event numbers but not the kernel argument
or the CPU output arrays. Both observed buffer unlocks predate the
group entry. No advancing group return or race Present was recorded.

#### Jarama: one process from a fresh publication to the moving frame

Case 55 records the first moving state from the scene update to the
displayed buffers in **one process** (PID 38028, device `0x0F8D9100`).
The worker observations use hardware breakpoints. The recorded
`dispatch` is entry to the mode-8 job runner, not queue submission.
Each advancing group has one matching job, kernel call and return for
solver `0x3584C030`. The worker and group deltas agree bit for bit.
The first two groups preserve all positions and velocities. Each
following group consumes the preceding group's output bytes.

| Step | View and wind publication | Gate | Runner / kernel / return | Group end | Distance | Decision |
|---|---:|---:|---|---:|---:|---|
| 1 | 1928 | 1936 | — | 1937 | 347.333 m | Held |
| 2 | 1941 | 1943 | — | 1944 | 346.105 m | Held |
| 3 | 1948 | 1954 | 1955 / 1956 / 1957 | 1958 | 55.463 m | Advance |
| 4 | 1967 | 1973 | 1974 / 1975 / 1976 | 1977 | 55.467 m | Advance |

All four camera decisions match the range and cone test. The full
startup check **still fails**: publication 1928 returned five nonzero
wind offsets before the actor was identified at 1934. Gate 1936 saw
five zeros. As in case 51, the next publication began with zeros.
The writer is unknown. The last three publications agree with their
gates and the intervening wind state is continuous. Both advancing
steps have fresh views and wind. The confirmed moving interval does
not require inferring the wind at startup.

| Pair | IB lock–unlock | VB lock–unlock | Indexed draws | Successful Present | First actor in VB |
|---|---|---|---|---:|---|
| A | 1949–1950 | 1951–1952 | 1959–1962 | 1963 | Rest after step 2 |
| B | 1968–1969 | 1970–1971 | 1978–1981 | 1982 | Step 3 output |

For each upload, the first 42 positions extracted from the 32-byte
vertex records match the CPU state at the last group return **before
the lock**. Neither matches the later state at draw time. In particular,
step 3 finished before A was drawn, but its output first appears in B.
Step 4 returned before B was drawn. No third upload is needed to show
step 3, and these two frames do not establish presentation of step 4.

| SHA-256 prefix | A | B |
|---|---|---|
| First actor XYZ (504 bytes) | `6e45e9bc5868` | `d372d185a98c` |
| First actor CPU velocity | `696bda342649` | `1de7dd6d6812` |
| All 336 XYZ | `c47002a5639f` | `9646e0ed8145` |
| Vertex buffer | `502956217c82` | `3eb725d3af2f` |
| Index buffer | `93b5ce2c7e57` | `93b5ce2c7e57` |

All 336 positions changed, including 24 pins. Exactly the 96 normals
on the pin rings changed. Previous free positions with current pins
reproduce all normals within 3.77e−7 per component. Previous positions
alone miss by up to 0.01369; integrated positions by 0.69644.

The measured kernel deltas were 0.0500000007 and 0.0494311713 s.
All 78 free velocity triples agree with integration at those deltas;
50 also agree with the correction calculation. The published wind
deltas (0.0475302003 and 0.0503423400 s) match none. This run cannot
identify which correction flags were set. It verifies the native data
flow, not visual parity of the port's flag.

#### Field age, scene history and presentation

The scene publication and the solver have **different clocks**. In the
two retained runs (51 and 55), each of the last three publications takes
the preceding task's uncapped delta, byte for byte. Starting at the
observed zero offsets of the first held gate, sum completed task deltas
and apply the installed direction, maximum speed, advection factors and
periods to those sums. All five offsets at all eight gates agree within
0.0000034 m. Including the current task instead misses by at least
0.1417 m in 51 and 0.2457 m in 55 (largest lane per gate). The earlier
independent Jarama and Le Mans polls also put the change in field age
within 0.2 microseconds of the prior sample's delta on four intervals.
Only the solver uses the current delta capped at 50 ms. This accounts
for the observable reset boundary without identifying its writer.

The field also depends on which scenes ran before the race. To test
that independently, use the two successive uploads in each process.
Start from the first positions and zero velocity, use the second
upload's pins and pre-step normals, sample at the **old** head, and
solve the installed 101 links with one extension pass. Score only the
39 free positions of each advancing flag. For this test use the measured
group delta (also measured at the kernel in 55). Among 64 successive
fields from a fresh stream, the second has the smallest RMS error on
every moving span, without fitting a wind vector to the target.

| Run | Moving spans | Median RMS, first field | Second field | Second field with current delta included in its age |
|---|---:|---:|---:|---:|
| 51 | 7/8 | 3.114 mm | 0.0133 mm | 0.619 mm |
| 55 | 8/8 | 3.985 mm | 0.0126 mm | 2.364 mm |

The eighth flag in 51 is unchanged at 236.19 m, beyond the 228.53 m
limit. Its counterpart in 55 is at 188.33 m and moves. The comparison
uses the measured pin and normal inputs; it is not an independent
prediction of those inputs, nor a count of the original loader calls.

In the installed data, all three garages have a valid wind field, and
the first two have zero cached cloth actors. The port previously skipped
those fields altogether. Wind now starts when a rendered track world
activates, even without moving cloth. The host keeps the same field
across menu pages of one garage; the next race consumes a new field.
A cancelled build consumes none. A direct load without a preceding
garage still starts with its own first field. This is a scene-lifetime
rule, not a wind generation selected by track. The mesh update publishes
the previous completed pose and its associated normals before advancing
the next group. Pausing holds the visible mesh and restarting discards
any unpublished motion.

#### From cached geometry to changing fold light

The second check starts the Rust solver from the installed cache and
attachment transforms, rather than resetting it to each job's measured
input. For the tracked actor in each run, carry the first result and
velocity into the second solve. Use the measured task times, including
the initial two holds. The free-point RMS errors in millimetres are
0.00024 and 0.02223 (55), 0.00025 and 0.00249 (51). Second-step velocity
RMS is below 0.00045 m/s in both. These are short intervals; the results
do not establish long-term phase lock or the correction flag bits.

All four index uploads agree with the installed quads, and both UV pairs
on all 336 vertices agree after packing the two sides. The front mesh
uses the positive cross product in index order; the stored normal in the
single two-sided reference buffer uses the reverse order. The port sends
the opposite sign to its back mesh. With the sign convention accounted
for, the maximum difference in the vertex dot product with the route sun
is below 0.000001 on the observed positions with updated pins. Rebuilding
normals from the integrated pose instead raises it to 0.232 (51) and
0.670 (55). This checks inputs, not which face won the depth test, the
shadow visibility or the final colour of an unrelated frame.

## Ordinary spectator motion and lifecycle on current main

G408 exercises standing spectators and source camera flashes through the
ordinary Shibuya race. The two animation frames retain a stable backdrop.
Both same-tick pause samples freeze the spectator crop exactly. The separate
ordinary sequence restarts, enters replay, performs Flashback and enters replay
again. Together with G388's ordinary walking actors and G386's decoded crowd
audio, this checks the shared spectator behavior across the existing source
layouts. The selected replay camera and physical audio output remain unmeasured
for this comparison.

### Billboard coverage with multisampling

The original card pass uses its texture alpha to select which samples write
colour and depth. A later sky draw can still fill the uncovered samples. An
archived Jarama draw and a separate live Vulkan colour marker distinguish this
edge coverage from the card colour and sky texture. On nine partially covered
pixels with matching card alpha, the previous hardware mask covers both samples
where the original leaves one open.

The shared Vulkan material selects the measured coverage order for 2× and 4×
MSAA and uses one alpha coverage calculation. Single-sample mode still applies
the regular material cutout. The measurements and runtime checks are in [G437](../log/G0437.md).

### A camera turn and a distance cut

Both SF08 hand panels are outside a common clip plane on frames 3800–3825
and return on 3826. Free cloth moves on all 27 steps from the last visible
sample through return. Pinned edges move less than 0.22 mm. Reconstruct
the normal from the preceding uploaded surface, the last surface before
the cut or the current surface. The two panels' p90 angular errors are
0.019°/0.019°, 74.88°/67.94° and 10.10°/9.55°, respectively. Return alone
gives medians below 0.01° for the preceding surface and over 51° for a
frozen one. These stationary attachments test cloth, not a hidden wave.

Three Jarama runs replayed identical driving inputs with the same car
poses and a Danger cue at tick 959. Looking backwards in place for
frames 15–40 of 89 gives the same Start → Mid tick (1076) as keeping
the official in sight. On all 48 return frames the red-panel mask
differs by at most ten pixels in the fixed comparison area. Moving the
camera 225 m away instead removes the nearby pair. It reappears at tick
1052; Mid starts on 1131, 55 ticks later than the control. This is the
port's role-demand hold. It does not show that the original resets cloth
or advances an undemanded pose on a long distance cut.

### Shared stance motion

`0x00761EC0` enumerates definitions, texture variants and their billboard
stances. It saves the variant's base index and initializes one phase
per stance with `(rand() % 1000) * 0.001 * 360`. `0x00759B10` loads
`swaySpeed` in degrees per time unit and converts `swayMax` to radians.
`0x00639EA0` passes the plugin delta via `+0xA4` to `0x00764FE0`, then
`0x007595B0` advances the table. `0x00773400` rotates the two upper
corners about the lower midpoint. The angle is `swayMax * sin(phase)`
with both in radians. Horizontal and vertical instance scales apply
after rotation. The lower corners stay fixed. `0x00751970` uses the
selected table row for each expanded quad.

Follow the active billboard shader, offset and vertex range back to the
buffer lock and copy. Group unscaled packed corners by the four UV pairs
within each draw. There were no conflicting corner sets for a UV key in
any draw. All 52 installed stances specify 120°/s and 1.375° peak. Use
the independently unwrapped foliage clock, infer only an initial phase
from at most the first third (at most 55 observations) per key, then
predict both top corners without refitting. Each sequence contained 16 UV
keys. The old translation gets its own fitted initial phase per key, a
more favourable condition than its actual per-placement phase.

| Sequence | Draws / submitted cards | Held-out stance samples | RMS mm: translation | Rotation at 15 Hz | Rotation at shown time |
|---|---:|---:|---:|---:|---:|
| SF08 | 360 / 1,162,726 | 3,512 | 31.15 | 2.65 | 0.68 |
| Milan07 | 481 / 920,752 | 6,768 | 41.94 | 1.97 | 0.67 |
| SF12 | 303 / 962,310 | 2,824 | 33.09 | 2.52 | 0.62 |

Three Milan draws lacked an independent clock sample. SF12 is the
modified-tree diagnostic, not another layout. The renderer evaluates the
stance at displayed race/replay time, including on re-entry. It uses
the XML speed and limit and a repeatable scene-local CRT sequence.
Pre-scene RNG consumption, ordering across definition sets and absolute
start phase are unknown. No fitted phases or captures are used in play.

### Spectator slot selection

`0x00639EA0` supplies a second input to `0x00764FE0`. When plugin `+0xF4`
is non-null and its `+0x10` float is nonpositive it supplies the length
of all four floats at plugin `+0x110` and clears the override. Otherwise
the override sets manager `+0x4174` to 1. With the override clear,
`0x0075C3F0` interpolates the rate from the five `excitementBehaviour`
fields, integrates with the absolute delta and clamps to [0,1]. Shipped
rates rise from zero at speed 1 to 0.1/s at 10 and never decrease.
`0x005FD4C0` calls `0x0062DD70` with `this = plugin + 0xF0`.
The member at `this + 4` is therefore the same object as plugin `+0xF4`.
With the manager, car and body available, `0x009EE380(0)` selects the
first local human car; from car `+0x24` and then `+0xDB0`, the linear
velocity getter `0x00A69800` writes to `this + 0x20`, i.e. plugin
`+0x110`. `0x00A69630` writes the pose separately at `this + 0x30`.
The speed input is the player's body velocity, not camera motion or
the nearest opponent.

`0x0064B860` allocates the member's 20-byte state with `+0x0C = 8.0`
and `+0x10 = 0`, and registers the `BroadcastMessage_CrowdState`
receiver `0x0062DCE0`. Its seven-way table at `0x0062DD40` sends
code 0 to `0x0062DCA0`: reset group actions (`0x007571D0` with 1),
copy the eight seconds into the timer and enable its decrement.
Code 1 instead enters `0x0062DC80` for `startFlag`. A green flag alone
is not evidence for the override. The race reset handler `0x0065B2C0`
posts code 0 directly with the same `0x00CE789C` message table that
`0x00680600` uses to copy the six flag edges from `0x0064BA60`.

Crucially, the manager initializer `0x00770570` already stores 1.0 at
`+0x4174` (`0x00770679`, from `0x00CAF888`). In the range
`0x740000..0x780000`, the only other literal displacement `0x4174`
is the address taken in `0x00764FE0`. With the installed zero lowering
rate, speed cannot reduce that initial value. The race reset override
reinforces it for eight seconds. Thus a stationary player by itself
does **not** justify a neutral crowd or a fixed waiting time between
actions. This static chain does not exclude indirect writes or a
mode forcing Base Idle separately.

`0x00759B10` makes each `excitementSet` cumulative before sorting;
`0x00751F90` clamps to the endpoint rows or interpolates all five fields
between knots. In `0x00763A30` a populated random slot uses the first
placement's definition and a draw `(rand() % 10000) * 0.0001`. The first
inclusive threshold hit selects performance 6, 4 or 5; above all three
selects 3. A separate mode forces 2. A threshold of zero still admits
the zero draw. These are writes to the slot's performance input, not
proof that a new clip starts on every draw.

Placement `+0x32` low six bits remember a candidate slot; `+0x2D` is the
assigned one. On completion the placement chooses again from the group's
random range. A candidate at a boundary or within 0.1 s of the starting
endpoint can take it immediately; otherwise it returns to base slot
zero while waiting. Reverse motion uses the other endpoint. Unused random
slots at least 0.1 s into the clip reset to the starting endpoint. These
rules are distinct from the contact-driven recoil bank and the clock for
distant cards.

The job calls `0x0076CB90` at `0x0076D455` with the actor and job delta
before advancing the timer with that same delta. While the remaining time
exceeds the step, ordinary performances return without selecting another
clip. Performance 1 (Danger) can interrupt once, latched at actor `+0x15C`.
At a boundary a nonzero `+0x168` gates normal reselection. With that gate
clear, a queued transition can precede a fresh category lookup. The live
distribution of occupied slots and pending transitions remains open.
`0x007521A0` handles the separate speed-keyed `lodSet` tables, not these
performance weights. Its rows have 21 fields, including five quotas
truncated to integers after interpolation.

The LOD input has a different owner. `0x0075DE80` reads the view
position at its first argument `+0x110` and supplies W=1. `0x00757760`
differences it against manager `+0x4150`, dividing by the absolute step
above 0.0001. First use and tiny steps give zero. A separate override
passes −999. The current position becomes the next baseline. Sharing
an offset with the plugin's excitement input does not imply the same
object or value.

`0x00608940` passes false for modes 0 and 7 and true otherwise to
`0x0062DAB0`, which writes the LOD override at manager `+0x4169`.
Other scene calls are independent: `0x0062D860` dispatches to manager
`+0x3D00` before the velocity update and `0x0062D990` forwards a spatial
query after it. `0x005FCC30` submits a render request for the named
plugin. `0x006005A0` and `0x00600620` walk cars except kind 3; their
helpers `0x00760750` and `0x00760770` pass the contact listener to the
car body. These paths do not feed a per-vehicle speed into excitement.

The `OrganismPlugin` string at `0x00CE1430` identifies the static plugin
at `0x00DB8090` with table `0x00CF2A20`; its `+0x18` update entry is
`0x00639EA0`. Adjacent callbacks check manager availability (`0x0062D770`),
clear frame inputs (`0x0062D970`) and release the manager (`0x0064AD50`).
`0x0062D780` forwards registration data to the manager if present;
`0x0062D790` performs a gated update using the view and a direction
from the provider at `+0x1B0`, defaulting to downward. Neither supplies
the four floats for excitement.

### How many poses reach a draw

For SF08 and Milan07 join each indexed `crowd_skin_skin` draw to both
vertex buffers through their latest locks, offsets, strides, draw range
and stream frequency. Require both copies to be in the same display
interval as the draw. In the first 155 submitted frames of each capture,
all 49,134 and 53,867 stream-one XYZ records matched saved placements
exactly. Compare the deformed local XYZ arrays of stream zero by placement
group and vertex count. No spectator ID repeated for one detail in one
frame. These are submitted instances; they need not all pass depth.

| Group | Random slots in map | Peak simultaneous distinct shapes SF08 / Milan07 | Largest group sharing one shape SF08 / Milan07 |
|---|---:|---:|---:|
| Men standing | 6 | 7 / 7 | 53 / 37 |
| Women standing | 3 | 4 / 4 | 29 / 25 |
| Men seated | 4 | — / 5 | — / 30 |
| Women seated | 2 | — / 3 | — / 26 |
| Men leaning | 4 | 3 / — | 7 / — |
| Women leaning | 2 | 3 / — | 3 / — |

Use draw membership rather than buffer addresses to test persistence.
Of pairs sharing a draw and still submitted at that detail next frame,
98.25–99.83% stay together on the most populated detail of each group.
That is compatible with a base slot plus shared actions; the observations
do not label a particular draw as the base or discriminate identical
poses in different slots. Men leaning reach four simultaneous draws but
only three distinct vertex arrays. In standing groups the largest vertex
displacement exceeds 5 mm on 30,963 of 45,342 consecutive same-detail
actor steps in SF08 and 27,575 of 32,986 in Milan07. These figures
include clip changes; they are not a clip selection probability. In
particular, assigning every placement an independent phase and adding an
eight-second idle interval to every action does not describe the draws.

There are 337 changes in vertex count for a spectator still submitted in
the next frame. No spectator was submitted at two details simultaneously.
For each pair sharing a draw and changing together to the same new detail,
879 of 879 pair observations still share a draw. When only one changes and
returns within 12 frames, 182 of 187 comparable pairs are together again.
The pairs are correlated (many belong to one draw). This is evidence for
keeping the assignment above the mesh-detail selection, not for a separate
random phase per detail or for a particular clip name.

The six ordinary spectator Action selections contain 39 source clips:
13/11 standing, 5/5 seated, 3/2 leaning (men/women). The ordinary L4/S4
target and semantic sets match the corresponding Base Idle in all 39:
31 channels each. Every time is on the 30 Hz bank grid to within 0.000016
of a sample, with durations of 70 to 292 intervals. Three clips also
reference B1 packets; those name `MATTS CAMERA` or `Point01` component
axes. A complete skeleton does not establish that these extra channels
control the separately emitted camera flashes.

### Flash origins and lifetime

The three trace windows contain 953 successful flash draws with 1,362
quads (Milan07 290, SF08 634, SF12 438). All use a vertex upload from
the current interval. Average the four corners to recover the origin;
the side length equals twice the opacity to within 0.062 mm. Of 384
new pulses with opacity one, **none** originate at the fixed 1.7 m
fallback. The nearest fallback is over 11 cm away. Matching subsequent
quads by centre rather than a guessed actor resolves a collision between
two nearest-actor labels in SF08. Two pulses already active when sampling
starts have no predecessor. The remaining 976 continuations retain their
world centre to within 0.01 mm. On the 964 steps with the independent
race clock and valid neighbours, the largest absolute error predicting
opacity with `previous - delta / 0.30` is below 0.000003. Using either
adjacent delta raises the median error by over two orders of magnitude.

To test the emitter, transform the observed origin into each nearby
placement's local axes. Search the line segments between consecutive
joint positions of the matching authored Base Idle and Action clips,
without fitting the trajectory to any pulse. For each landmark keep
the smallest distance across those candidates. At a 5 mm tolerance:

| Window | Starts | Left hand | Right hand | Finger 11 | Head | Hand shifted 10 cm |
|---|---:|---:|---:|---:|---:|---:|
| Milan07 | 74 | 33 | 27 | 3 | 0 | 3 |
| SF08 | 164 | 58 | 64 | 5 | 0 | 3 |
| SF12 | 146 | 62 | 51 | 10 | 0 | 4 |

No pulse matched both sides at that tolerance. Median nearest hand
distances were 0.88, 1.14 and 0.54 mm. A candidate search does not
identify the live actor, clip, phase or exact pointer. Both hand origins
coincide with their prop helpers to within 0.001 mm in all seven inspected
male and female rigs. This cannot distinguish a hand from its helper.
`0x007528A0` uses the only available attachment, or one random low bit
when both exist (`+0x520`, `+0x524`), otherwise the local fallback.
The placement rotation and translation apply once, without the card's
random scale. There is no need to infer a camera from a B1 helper name
or to move the flash along with a hand after birth.

### Shared near actions in the renderer

The regular actor bank uses `instanceMap.numRandomAnims` as its number
of concurrent action slots. The single uniform Action branch is visited
in catalogue order. Repeated draws from seed one missed two of thirteen
male standing clips and one of eleven female clips in a 24-attempt
search. Enumeration is for loading only. At run time, one random stream
per group selects a clip at each slot boundary in chronological order,
breaking ties by slot number.

The skeleton sampler requires exactly the Base Idle set of ordinary
channel names **and** channel kinds. For Action only it skips separately
framed Bezier helper packets when that check succeeds. Helpers do not
set the duration, provide joint transforms or trigger camera flashes.
Neither the explicit diagnostic binding nor the flag path opts in.
The bank keeps joint transforms on the authored 30 Hz grid, including
both endpoints. Linear interpolation of matrix elements between keys
is an approximation. Only occupied slots deform vertices. Each has one
streamed mesh per detail, with a pose-local sort centre. Details can
share the bank only if the hierarchy, saved locals, palette order
and inverse binds agree.

An actor leaving a clip draws one candidate from its own stream. If
the join window has closed, it waits in Base Idle until that candidate
restarts. A local recoil takes precedence. An actor released too late
also waits in Base Idle. Rewinding reuses the group timeline and
reconstructs individual membership when needed. Neither the order of
visible actors nor their current mesh detail determines the draws.

This is a deterministic approximation. Empty slots keep their clock
here, whereas the original can reset unused slots. The first random
state, exact eligibility and B1 prop behaviour are unknown. Adjacent
seeds for separate slots correlated opening choices: over eight group
seeds the four male leaning slots averaged 1.75 distinct opening clips,
versus 2.5 using one sequence for the group. In a separate duration
model (128 actors per group for 120 s) all six banks visited every
variant in each of eight runs. This checks the selection model, not
the identity or visibility of any particular spectator.

Check the hand positions on both sides of an action change separately
from the interpolation inside a clip. On the European spectator rigs,
all 353 ordered pairs within the six banks have endpoint gaps at most
10.58 mm. The largest distance to Base Idle is 14.79 mm for seated men;
direct joins in that group are within 2.03 mm. These are endpoint
distances. A late join can start part-way through the first 0.1 s, and
a Danger cue can interrupt a moving pose. Neither is an endpoint test.

The first implementation entered Danger through Base Idle. In matched
Milan and Yokohama impacts this put raised arms down in one frame,
before the recoil began. At the cue the renderer now looks up the
outgoing slot just before the recorded time, including on a replay seek
or a return from cards. During the existing 0.2 s entry interval it
blends relative joint rotations along the shortest arc, then reapplies
the bind transforms. A helper missing from the skinning palette is part
of the transform between the nearest represented parent and child.
This keeps a rotating arm from folding into the torso during the blend.
The hand query uses the same palette. Each admitted recoil variant
reserves a mesh per outgoing slot and one shared mesh for the rest
of the response, within the ordinary vertex budget. The transition
policy is a presentation choice; the exact original blend is unknown.

### Washington gesture timing

The F1638 film is a 60 Hz render of F1637. The owner's report of
individual jerks is compatible with **zero held frames**. A hand can
move on every step but skip part of a gesture. Use the final moving
shot (frames 2217–2388, zero based), long after the logged impact
response at tick 157. Film frame 873 starts the staged take. Check
the original capture PNGs as well as the encoded frames.

Reconstruct the six groups in file order, the shared lanes and the
member choices at the recorded fractional ticks. Use the USA meshes
and the 30 Hz joint samples, including the endpoint. Project the head
and hands with the 52° lens and interpolated camera keys. Centre each
crop on a fixed world point 1.56 m above the placement, not a moving
joint. Track local image features around the expected hand and head
in the unencoded images, rejecting inconsistent forward/backward tracks.
These are local motion estimates; overlapping people can corrupt them.

| Film step | Placement index in the regular population | Observation |
|---|---:|---|
| 2274 → 2275 (37.917 s) | 5039 | Within `m_np_s1_ex_09`, left-hand steps increase from 3.1 to 9.3 px, then 9.9 and 11.0. Projected steps are 4.0, 10.0, 9.1 and 8.2 px. The other hand moves about 1–2 px. |
| 2306 → 2307 (38.450 s) | 5053 | Both arms accelerate in `m_np_s1_ex_04`. The source left hand advances 6, 49, 98 and 87 mm on consecutive displayed steps. Occlusion makes the individual optical tracks less reliable here. |
| 2359 → 2360 (39.333 s) | 5077 | The man in the stars-and-stripes hat joins `m_np_s1_ex_09` from `m_np_s1_en_02`. The left-hand region moves 0.6, **11.5**, 4.2 px; the head 1.0, **4.8**, 2.0 px. Predictions are 1.4, **10.2**, 2.2 and 0, **4.5**, 2.2 px. |

The third case is a late join. At the last outgoing sample the action
is 3.9911 s into a 4 s clip. One display step later the shared target
is already 74.5 ms in, within the 100 ms join window. The predicted
left-hand step jumps from 1.2 to 51.7 mm. A first-key to last-key
comparison cannot test this case. The first two cases instead occur
inside a single source action. Do not smooth all gestures or slow the
shared clock based on these examples. For the late entrant, test a
continuous transition into the existing group pose, keeping the other
members' timing, hand attachments and replay seeks consistent. Compare
at normal speed on a second route before adopting a change.

### Washington: doubled people and lost gestures

The F1640 review also shows a different failure behind the tracked
hands. Use the complete F1638 capture PNGs, not just the edited crops.
A spectator can have two silhouettes at the same time. When the nearer
representation disappears, the surviving one can be in a different pose.
Counting unchanged frames or checking clip boundaries misses both.

The installed `generic/basic` profile in `anims/crowdDefs.xml` has two
independent ramps. After lens scaling and placement bias, card coverage
rises from 0 to 1 over 20–30 m. Mesh coverage falls from 1 to 0 over
30–40 m. `crowd_population/standing_lod.rs` truncates each to a byte.
In this Enhanced DLAA capture the single-sample card mask accepts a
fully opaque texel at byte 115 (`0.45`), while a standing mesh passes
at 128 (`128/255`). See `crowd_billboards.rs`, `crowd_preview.wgsl`
and `install_distance_prepass` in `crowd_preview.rs`. Thus the interior
of a card can start passing at 24.51 m while the whole mesh still
passes, and the mesh can go away at about 34.98 m while the card is
fully enabled. These are **scaled distances**, not universal world
radii. The view-facing card sways but does not follow the animated
body's lean, hand position or turn. Depth testing only hides the parts
of the two silhouettes that cover the same pixels.

Reconstruct the last camera move from the fractional film ticks,
interpolated car position, smooth camera keys, 52° lens and route
placements. All four examples have zero distance offset. Times in
column one are in the earlier **slowed review**, not race time. The
two views at 6.42 and 10.33 s show the **same** event.

| Review time | Movie frames | Regular index | Predicted card / mesh bytes | What changes in the PNGs |
|---|---|---:|---|---|
| 6.42 and 10.33 s | 2297 → 2298 | 5039 | 114 → 115 / 255 | An upright figure appears through the leaning man in red. |
| 13.23 s | 2326 → 2327 | 5122 | 255 / 128 → 127 | A raised arm vanishes and a green shirt faces the camera. |
| 13.83 s | 2332 → 2333 | 306 | 113 → 115 / 255 | An extra leg appears beside the stationary woman in shorts. |
| 13.93 s | 2333 → 2334 | 5110 | 255 / 128 → 127 | The raised arm under the awning disappears. |

These are predictions from the rendering inputs, not recorded GPU tags.
The predicted Action or Idle is unchanged across each pair. Both
mesh losses are visible in the fixed screen crop; following the
foreground person can put them outside the other crop.

Across the full final shot, test projected boxes around placements,
resampled to 64 × 128. Count pixels changing by more than 18 grayscale
codes. At 13/30 predicted card entries and 16/37 mesh exits the fraction
jumps by more than three percentage points above the median of the
three preceding and three following steps. Moving the tested step by
one frame either way gives 0/30 and 1/30 for cards, 3/37 and 2/37 for
meshes. This is a timing check, not a count of people disappearing.
Other people and occlusion affect the boxes. At the 20 m mesh detail
change there are also hand shape changes (5051, 2312 → 2313), but
the aggregate test there does not isolate a spike.

Check the handover in both camera directions, holding the pose, palette
and placement fixed first, then with moving arms. Inspect colour, depth
and motion together. Separate the ordinary single-sample path from
paired coverage and MSAA. The source ramps do not establish which
passes and sample masks the original used on each path. The earlier
Milan sweep's zero held frames do not establish a clean handover.

### Washington: changes off the tracked person

The four examples above are not an inventory. There are **144 distinct
source steps** in the review, not 1,273 unique opportunities for a pop.
The three ranges overlap. The two panes show the same race time with
different boundaries; normal playback and slow motion repeat each
step. Count a change by placement and source frame. Two people can
change on the same step, and an arm or leg can enter a crop while its
owner's centre is still outside.

I compared the 1,274 decoded frames of the review with the edit made
directly from the saved PNGs. The latter keeps the real edge of the
frame and omits the fade to black. Across both panes up to source frame
2362, the minimum interior luminance correlation was 0.9984 after
accounting for the half-pixel sampling of the tracked crop. I used the
clean edit to check the end of the shot, where the original edit loses
contrast.

For each of the 60 + 60 + 59 within-shot steps, I combined both
in-bounds panes in source coordinates, estimated local camera motion,
then searched in **both** directions for new or lost colour outside a
small moving neighbourhood. Only after ranking the changes did I
compare locations with the predicted heads, hands and model switches.
This catches changes at the edge of a group without having to predict
who owns every visible pixel. It can miss low-contrast changes and
confuse fast movement with disappearance.

There are 7 predicted card entries and 15 mesh exits with at least
one point on the placement's vertical axis in a pane (sample heights
0, 0.3, 0.7, 1, 1.4, 1.8 and 2.2 m). Testing the centre alone gave
7 and 10. **These numbers are not counts of visible defects.**
The axis test includes hidden people and excludes some extended arms.
In particular, at 2298 the large change at 5039 and a smaller one in
the back row at 5118 occupy different parts of the second shot. The
legs at 305 on frame 2304 appear in the first tracked pane and again
in the second shot. This is one change.

#### A hand can change shape before the card appears

The hand at 6.92 s in the first review changes from a fist to a thin
strip. This happens again at 10.83 s because the edit repeats frame
2303. The extended arm is behind the man with his arm down. The latter
also has a discontinuity, but later, at 12.83 s. Neither requires a
switch to a billboard or a new gesture.

I projected both adjacent levels of the USA male and female geometry
at **each** of the two animation times, keeping the camera, joint
palette and root the same between levels. For this bank the four
selected levels start at the second most detailed mesh. The 20 m
change takes the male mesh from 336 to 178 triangles and the female
mesh from 366 to 168. The vertex counts with a hand or finger as the
largest weight go from 42 to 24 and 32 to 12 respectively. The
lower-detail hand is not simply a smaller version of the other hand:
from some views it is wider.

I checked the clean frames in a moving 52 × 64 window at each candidate.
For each frame, measure the median luminance of the pixels predicted
inside the finer silhouette and outside the coarser one with a one-pixel
margin. A sharp increase means that the bright pavement becomes visible
where the finer mesh would still cover it.

| Placement | Frames | Same pose source across the pair | Luminance before → after |
|---:|---|---|---:|
| 5052 | 2301 → 2302 | `m_np_s1_ex_04` | 37 → 118 |
| 5050 | 2302 → 2303 | `m_np_s1_en_04` | 59.5 → 109 |
| 312 | 2315 → 2316 | female idle | 90 → 167 |
| 5056 | 2322 → 2323 | male idle | 57 → 115 |
| 311 | 2329 → 2330 | `f_np_s1_ex_06` | 65 → 156 |

These are selected examples, not a population rate. At 5050 the two
levels cover 115 vs 65 pixels in the hand's 14 × 24 subwindow at
2302, then 114 vs 66 at 2303. Changing time alone does not reproduce
the sudden narrowing. At 5056 the observed edge is one frame earlier
than the reconstructed threshold (19.9924 m at 2323). Avoid claiming
an exact slot selection from projection alone. A remedy confined to
the mesh/card transition would still leave these discontinuities.

The third shot has a different risk. Of 13 reconstructed clip changes
with a projected hand or head in the review and the mesh inside the
nominal cutoff, only 5077 enters more than one frame into the new
gesture. Neighbouring raised arms can also accelerate in unison inside
a shared gesture. Tracking a patch around a projected hand often
follows the person in front or the background instead. The extra tracks
at 5106, 5110, 5113 and 322 do not establish additional late joins.

#### Washington: moving one distance at a time

I repeated the last F1638 shot three times with the film build, Vulkan,
Enhanced, DLAA, 3840 × 2160 at 60 Hz. All 172 sample times in each run
matched the original shot (frames 2217–2388). All 364 uncompressed
baseline crops matched the corresponding clean review panes closely
(minimum grayscale correlation 0.999055, median 0.999437). The camera,
vehicle inputs, seed, lighting and executable were the same throughout.
In private copies of the profile I changed:

* **Detail:** `skin1Dist` from 20 to 21, retaining the original fades.
* **Fade:** the common endpoint at 30 to 31, retaining all mesh detail
  distances. This extends the card ramp from 20–30 to 20–31 and shortens
  the mesh ramp from 30–40 to 31–40. At the single-sample cutoffs it
  moves the opaque card edge by about 0.45 m and the mesh edge by
  about 0.50 m in scaled distance. Neither jumps a whole metre.

I tracked a 52 × 64 pixel region around each marked change using the
projected placement at one metre height. I counted a pixel when any
colour channel changed by more than 18 byte values. At each original
step the relevant control differed from the baseline in 180–1,084
pixels, the other in 0–5. The table gives **adjacent-frame** counts in
each run at that step. The last column gives the later frame with the
largest excess of adjacent-frame changes over baseline in the relevant
control, from four frames before the original step through five frames
after the predicted new crossing. Times use the original film numbering.

| Placement | Visible change | Frame | Baseline | Detail | Fade | Later step |
|---:|---|---:|---:|---:|---:|---:|
| 5103 | card appears | 2249 | 461 | 461 | 97 | 2260 |
| 5108 | mesh disappears | 2275 | 302 | 301 | 37 | 2283 |
| 5039 | card appears | 2298 | 1109 | 1111 | 92 | 2305 |
| 5118 | mesh disappears | 2298 | 325 | 326 | 10 | 2306 |
| 5052 | mesh detail | 2302 | 608 | 116 | 609 | 2317 |
| 5050 | mesh detail | 2303 | 229 | 7 | 228 | ambiguous |
| 305 | card appears | 2304 | 461 | 461 | 64 | 2310 |
| 5106 | mesh disappears | 2306 | 282 | 282 | 32 | 2314 |
| 312 | mesh detail | 2316 | 509 | 306 | 510 | 2331 |
| 5044 | card appears | 2317 | 680 | 677 | 94 | 2324 |
| 5056 | mesh detail | 2323 | 581 | 221 | 580 | 2340 |
| 5122 | mesh disappears | 2327 | 654 | 655 | 87 | 2335 |
| 311 | mesh detail | 2330 | 617 | 263 | 614 | 2346 |
| 306 | card appears | 2333 | 561 | 562 | 118 | 2341 |
| 5110 | mesh disappears | 2334 | 237 | 236 | 62 | 2343 |

For 14 of these 15 selected regions the later step also matched the
drop in the same-frame difference in a larger body window near the new
threshold. The two events on frame 2298 separate by one frame. At 5056
the increase on 2323 and drop on 2340 confirm the detail change despite
the one-frame error in the original projection. At 5050 the surrounding
motion obscures the return edge: the peak excess is on 2313. In a
smaller 32 × 35 hand window the same-frame detail difference falls from
67 pixels on 2317 to 11 on 2318 and zero on 2319. I can attribute the
first jump to detail but cannot isolate a second hand jerk on 2318.

For comparison, the head region at 5077 on frame 2360 has **346, 347,
345** changed pixels respectively. Neither control moves that jump.
This supports investigating entry into the shared action separately.
These tests establish causes for selected visible changes in this shot.
They do not count every defect, establish complete disappearance of a
person, or validate a new rendering default.

### The original's people turn their heads (row 707)

[D], static reading only; no frame of the original in motion was compared.

**Who decides.** `0x0075DF70` lets the people whose bodies are drawn vote once
per frame. A person votes when

- the point 1.7 m above the placement lies within the camera's field of view
  angle of its forward direction, and
- the player's car (`0x00608C1E` takes the local human car, `0x00A69880` the
  centre of its body) lies ahead of the person.

Each vote is the direction to the car and the person's own forward. The votes
are summed for each side of the route; `0x00756A60` marks the side once, from
the route point nearest to the middle of the person's group. A side weighs
`1/d^2`, with `d` the distance of its nearest voter. The heavier side gives
the whole crowd one direction to the car (render context +0x40), one forward
(+0x50) and a strength of `clamp(2 (share - 0.5), 0, 1)` (+0x68). All three
move a tenth of the way per drawn frame. When the side changes, the
directions jump and the strength restarts from zero. The two directions are
kept within 75 degrees of each other.

**Who follows.** `0x007551D0` hands them to every person whose map has
`hasHeadLook="1"` (visual +0x19C): the standing, leaning and sitting
spectators and the standing marshals; not the walkers, not the garages'
staff. The clip must allow it too (`headlookat` in `crowd_hla.xml`, passed to
`0x0074F530`); all 184 installed clips do.

**What turns.** `0x00763160` gives each person a `NeAnimLookAt` node for the
joint `Bip_01 Head` (constructor `0x0076C460`, 0xF0 bytes, evaluator
`0x00752C60`). `0x00754C00` stores the direction to the car (+0xC0) and the
forward (+0xA0) in it. The evaluator

- takes the direction as it is up to 60 degrees from the forward, and beyond
  that mixes the two linearly with the share `60 / angle`;
- expresses it in the frame of the forward, so the crowd shares one turn;
- builds the head from it: Z axis away from the car, X axis up, no roll.

`0x0074F720` lays this rotation over the clip's head with weight
`0.8 x strength`, from 0.01 on.

`0x00754C00` has a second way, for a selector with a blend set: a mix of left,
middle and right clips. All 27 installed selectors have `blendset_none`, so it
is never taken.

**The port** (row 756) does the same: `head_look.rs` in `crowd_billboards/`
holds the vote, `crowd_pose/head.rs` the turn. Differences:

- a tenth per drawn frame is taken as a tenth per 1/60 s, so the speed does
  not depend on the frame rate;
- a restart, a cut or a seek starts anew instead of sweeping over;
- the flag marshals follow the look but do not vote;
- cards do not turn their heads, as in the original;
- the phone leaves the heads as the clips have them: its cores are slow and
  nobody sees a head turn on its screen.

`GRID_CROWD_HEADS=0|1` leaves or turns the heads on either. Only the vertices
that hang from the head joint are skinned anew. No level of detail is left
out: the distant ones cost 0.02 ms a frame of 0.19 ms in Milan and of 0.10 ms
in Shibuya.

### How the original changes a person into a card

`0x0075DF70` makes the body and card lists from one distance per person
[D]. With the installed `generic/basic` profile, in scaled distance:

- the card fades in over 20-30 m and the body fades out over 30-40 m, so
  both are whole at 30 m;
- its final loop gives a card, with the same card ramp, to every person
  whose body was admitted;
- `0x00771010` picks the body detail at 10/20/40/50/60 m. The quotas are
  100/100/100/1000/1000 at a standing camera and 0/0/50/1000/1000 at 40 m/s,
  so the same person changes detail with speed as well as with distance.

The fade is coverage, not blending [O]. In the SF08 and Milan07 captures all
crowd bodies and cards are drawn with alpha test GREATER 127 and
alpha-to-coverage (`ADAPTIVETESS_Y` = `ATOC`). Blending is switched on, but
with factors ONE/ZERO. At 2x MSAA a person therefore has three states, with
steps at alpha 0.25 and 0.75. Doubled people and changes of body detail
(337 changes of vertex count in the captured frames) are thus the original's
own behaviour. Its coverage steps only soften the change.

The port drew the same two ramps with one sample per pixel. That left a
single hard step for each: the card appeared whole at byte 115 while the
body was still whole, and the body vanished at byte 128.

**What the port does instead** (rows 492 and 493). It keeps the distances at
which the body goes (30-40 m, track offset included) and drops the overlap:

- The card's share is what the body leaves. Both use one 4x4 threshold
  pattern (`handover_step`, `handover_threshold` in `crowd_preview.wgsl`,
  repeated as `HANDOVER` in `crowd_preview.rs` for the depth, motion and
  shadow passes). For all 256 bytes each pixel of the pattern belongs to
  exactly one of the two.
- A person whose body wins no place in the quota is a whole card. Before,
  such a person could be missing or partly faded.
- A body keeps its finest detail up to 50 m and has the coarsest beyond, at
  any speed. `GRID_CROWD_DETAIL=authored` restores the original's details;
  the phone keeps them. `GRID_CROWD_REACH=<factor>` scales the distances.
- A spectator joins a running clip at most one 30 Hz key late. The original
  allows 0.1 s (`0x00763A30`), which skips up to three keys of a gesture.

These are deliberate departures from the original.

**Checks** (F1824). Matched camera flights of the old and new
builds: Washington, Milan, San Francisco, Donington, Le Mans and Shibuya,
past people beside the road and past stands, there and back, with DLAA.
SMAA was flown at the Milan stand, TAA and the baseline look there and in
Washington with the moved sun. The track grade's motion blur needs a
single-sample view, so MSAA was off in all of these. It is on (4x) in the
baseline look with `--motion-shutter 0`, flown at the Milan stand and in
Washington with the moved sun: people have the same colours and gestures as
without MSAA. The old build drew them pale and idle there, and its log has no
`crowd_standing` line. An Instant
Replay frame at two moments each on Washington and Milan shows the same
people as before. After the Milan wall hit at tick 890 the same two groups
turn away and duck at the same tick.

A person still changes pose where the body gives way, because the card shows
its own fixed pose. The change is now spread over the fade instead of one
frame. Pixel statistics over whole flights do not separate the two builds:
camera motion dominates them. The evidence is matched crops of single people.

**Cost** on the owner's PC, 1080p race with 11 rivals, means of
two runs per arm in alternating order (`GRID_CROWD_DETAIL` and
`GRID_CROWD_SHADOWS` select the arms of one program):

| | Milan fps | GPU ms | render thread ms | San Francisco fps | GPU ms | render thread ms |
|---|---|---|---|---|---|---|
| before | 100.4 | 7.61 | 9.00 | 101.5 | 6.88 | 8.89 |
| handover and light | 99.8 | 7.69 | 9.07 | 102.2 | 6.86 | 8.86 |
| + steady body detail | 100.0 | 7.76 | 9.05 | 101.1 | 7.04 | 8.95 |
| + shadows of people | 99.0 | 7.80 | 9.15 | 98.3 | 7.13 | 9.24 |

Bodies kept to twice the distance (`GRID_CROWD_REACH=2`) cost up to 1.0 ms
more on the render thread (Milan 1080p), so the original's distance stays.

### Continuous motion of officials and walkers

In the SF08 reference, the unpropped official `ma_np` at placement 1
used the 62-vertex detail during frames 3881–4035. The largest vertex
displacement exceeded 3 mm on all 154 adjacent steps (median 19.23 mm).
Previously the 48-sample limit held `mar_np_s1_int_04` for about 97 ms
per sample. With a path rate of 0.33, which the port then also applied to
the clip, `mar_np_s1_wlk_02` held for 194 ms.

Compare held and interpolated positions of the head, hands and feet
against continuous evaluation of the source channels. At 60 Hz, offset
7 ms from the first key, interpolation reduced RMS for all 20 clip/rig
pairs, including `mar_np_s1_int_04` from 25.64 to 2.90 mm. Unchanged
steps fell from 4,800 to zero out of 5,587. This is a joint resampling
check, not a count of rendered frames. The renderer blends positions
and renormalises normals between cached samples, wrapping the last to
the first. Recoil clips instead interpolate up to their final key.

The interactive clock takes the fraction of the last fixed interval
used to draw the cars. It spans only consecutive ticks in one segment:
holds, restarts and cuts use the current tick. Replay uses its own
displayed time. Simulation and event recording remain on whole ticks.

### Flag helper cadence

In the original SF08 and Milan07 panel streams, take the contiguous
interval from the first to last pin motion above 5 mm. The largest of
the six pin displacements exceeds 0.01 mm on 72/72 and 194/194 steps
respectively, at median intervals of 44.4 and 43.5 ms. The two traces
establish moving anchors at their own cadence, not a 60 Hz render rate.

An independent 60 Hz resampling of the eleven Start, Danger and Finish
action and transition clips compares the `RH_Prop_Helper` transform
against the continuous joint hierarchy. Holding the previous one of
at most 48 samples gives 1,254 stationary steps out of 1,713. Using
the same number of samples **including the end key** and interpolating
between them gives zero. Position and orientation RMS both improve
on all eleven. For `mar_dan_tran_to_act_01`, position RMS falls from
43.4 to 2.6 mm. Wrapping that transition back to its first pose for
the last interpolation instead gives 123.2 mm. The diagnostic projects
the blended rotation onto an orthogonal basis; the figures are for
the helper, not the free cloth corners or final pixels.

For display the renderer keeps one body mesh per role group. It blends
the vertices and normals at the same clip fraction as the right-hand
helper. The helper's rotation follows the shortest arc **before** the
rigid attachment transform is applied. The cloth still integrates with
the previous pins, then aligns the displayed edge with the rod. Mixing
the rod translations directly would cut across the arc of the hand.

The fraction between ticks T and T+1 starts from the state at T and
uses the recorded demand at T+1. A new cue at T+1 does not take effect
early. Missing demand holds the pose. A reverse seek reconstructs the
earlier state from the cue and demand lanes; it does not play the
transition backwards from a future state. At the end of the recording
there is no following interval to interpolate.

Across all five held-action variants the source helper position agrees
within 0.002 mm at each of the 15 joins: entry to action, action to
itself, and action to exit. There is no need to blend a transition
back to its own first key to keep the attachment continuous.

### Flash placement on the shown pose

The emitter uses the same slot and displayed time as the body even
when the camera sees only a card. It applies the skinning palette to
the joint's bind origin: palette translation alone is a displacement.
Idle poses cache both origins. Recoil uses the same interpolated
palette and idle blend as the mesh. Only a new event needs a hand
query; it never uploads a second body. A single hand costs no draw
from the random stream, two cost one. The order of the two attachment
pointers is unknown; the port associates the even draw with the left
hand. The fixed local fallback covers absent bodies or hands. Replay
and Flashback use the saved world point until that event expires.
