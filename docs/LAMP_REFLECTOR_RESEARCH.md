# Lamp reflector material research

Initial19 October2026 static purchased-resource observations. Later validated optional pilots and their limits are recorded below; full original lamp optics/runtime-variant parity remains open.

## Separate reflectors, covers and matt parts

The current layered material classifier assigns Head/Rear Lights Glass roughness0.08. Head/Rear Lights Pod and Lights Pod Matt retain the generic roughness0.7 response. Thus a blanket glass-roughness fix addresses the wrong material. All five groups currently bind their diffuse to lights; original static general-bank evidence also supplies separate normal, dust/damage and emissive inputs.

Saved Lacetti constants distinguish the interiors: rear pod EnvironmentColour1 with FresnelMin/Max1; head pod EnvironmentColour1 with Min0.4/Max0.7; matt pod Min/Max0. These are original shader parameters, not metallicness or Bevy roughness. Do not copy their numbers directly into a PBR field. LOD0 vertex audit reports respectively6/2/2/2/2draws for rear pod/rear glass/head glass/matt pod/head pod; all saved words ff00ffff. Evidence remains private under reflection-owner01/lamp-vertex-mask-{source,summary}01.json.

## Linked static shader passes

The installed shaderpack contains group IDs car_light_pod and car_light_glass (without the .fx suffix used by mesh references). The initial exact .fx group search found no match; checking actual group IDs resolved this instead of guessing a pixel shader from a name substring.

- Pod passConfigMask1 links the part-state vertex program to the dust/specular/occlusion/reflective/normal/emissive fragment variant. Its saved pass uses alpha test GREATER0.5, depth test/write and opaque colour blending.
- Glass passConfigMask1 links its part-state vertex program to a separate headlights-glass fragment variant. It uses source-alpha blending and depth write. Reflection-mask32 variants have separate links/culling; these masks are saved configuration, not proof of runtime pass selection.
- Pod has a separate velocity/depth passConfigMask2. Any future visible-material change must preserve its temporal/depth presentation.

Selected pod and glass fragments both sample normal, environment, dust, diffuse crack, emissive and shadow inputs. Pod emission is gated by part state; glass also computes its own alpha response, so the cover must not inherit the opaque pod's authored environment blend. Both decode the original sampled environment via alpha; our direct-HDR local probes must not repeat that decode.

The selected pod vertex program inverts saved red into its normal-control output; its fragment uses that control when reconstructing the tangent-space normal. Under conventional savedARGB-to-RGBA decoding, saved red0 therefore enables this variant's normal response rather than disabling it. This narrows the earlier uncertainty for this statically linked pod variant, but backend channel conversion, runtime vertex changes and active intact/damaged selection remain unobserved. Do not generalize the result to the paint shader or blindly enable full damage normals everywhere.

## Evidence and reproduction

Purchased shaderpack SHA b6b29b80397d12def9c90f5afcff9ea8f335d07da3dc81e293273b468c9029a6. Private lamp-reflectors01/node-{2585,7842}.json preserves group descendants; programs.json preserves the initial inventory. Selected assembly SHA256 values:

| Selection | Assembly SHA256 |
| --- | --- |
| Pod fragment | 921bc327515fee31f70a49a4f69da4c35116b161229bc9da75bb5706c6e3e450 |
| Glass fragment | 41f93f1a3dd3265a86b75217a718f5a9cbd26b771d2d357e66bb7f5d7af623c6 |
| Pod vertex | 36cda6fbf1dd5ad476add322ed07dd0d3aa09a776d04e5e9f71d4e6b11b64ca7 |

Existing tools/disassemble_packed_grid_shader.py and installed Windows D3DDisassemble reused. First three commands used Python -I and failed importing the adjacent disassemble_grid_shader module before outputs; retry without -I succeeds. No tools installed, original resources/project modified or shader listings published. Python3.12.14; installed compiler disassembly header9.22.949.2248.

Next: isolated opt-in reflector-only environment/normal comparison, keeping cover/matt/opponent selection distinct and preserving lamp-state/cracked-glass handling. Keep class in material-cache key if the same base handle can receive different controls. The current delivered paint build remains unchanged.

## Default-off PBR/normal pilot (G185, validation in progress)

The first implemented pilot keeps StandardMaterial for damage compatibility. Four modes separate unchanged, authored PBR response, original normal atlas and combined. PBR head/rear values are respectively roughness0.18/0.24 and metallic0.8/0.55; these are authored trial parameters, not original parameter equivalence. No light emission, cover alpha, opaque/mask mode or matt trim change. Original normal atlas contains actual reflector/lens surface structure; linear upload uses texture_upload::image_linear and existing portable fallback. Frame reconstruction is explicitly approximate: saved orthogonalizable source frames where valid, MikkTSpace fallback only for requested player pod normals. Off/PBR-only removes added lamp tangents so disabled mesh pipeline layout is preserved.

PostStartup player-only material cloning avoids accidentally sharing new response with opponents using the same model/base handle. Cache key includes head/rear class; damage still sees a standard material, and its cracked diffuse swap clones all remaining properties/reset stores the actual original. Scope regression includes a marked opponent sharing the same source handle plus both head/rear classes and unchanged glass. First compile name-alias mistake and first missing-frame resource rejection retained; intermediate fallback test passes, final-source full validation and GPU inspection required before promotion. No original shader source or new custom shader included.

## Validated9e160be pilot and limits (20 October2026)

Frozen source9e160be7883dbf7e055c8947a334eb0ffe26502b, private executable SHA b1b4d3e0071069575e5d4779c992f37ed187dd4b14b663451d70ce5b1c4083ff. Release build6m56s with one Cargo job;773resource tests pass,0failed/ignored across12reported harness results. Feature/default workspace releaseClippy pass. CanonicalF455 matches6d7184ac5d5e416d8849a2c382f1042ef3c17719cedbbe2324f666d3416f0063 and quick24scenarios/120000ticks pass using archived tools with current core/Cargo.lock byte-unchanged proof, not newly compiled current tools.

Eight native1920x1080 SMAA static cases isolate off/PBR/normals/combined at front and rear views with a real moving1024HDRprobe. All pass; all eight pod materials attach, only normal/combined uploads the linear Bc1RgbaUnorm map through the shared helper. Full frames and native-pixel crops inspected: front reflector structure becomes more legible, rear lower lens has additional ribs, but rear clusters remain visibly flat and cover/alpha/source shader reconstruction is unfinished. This is an authored material improvement, not recovered1:1 optics or owner live acceptance. Enabled captures also differ outside the lamp crops; pixel-scope01.json records full-frame bounds, so no global outside-lamp pixel-invariance claim is made. ECS scope proves material selection separately.

Off static SMAA/moving-probe PNG is byte-identical to delivered9abb921 (mean/max0,0changedpixels), limited to this pose. Four600tick nativeDLAA cases off/combined at virtual30/300FPS have four equal physical exit records; sampled motion/depth/header arrays are byte-identical at both clocks (maximum0). VirtualFPS is not display performance and these samples do not settle all temporal/collision/damage behaviour. Native3840x2160/DLAA forcedRGBA8 succeeds with zeroBC assets; desktop fallback, not phone hardware or BC pixel equivalence. Antenna/asphalt temporal issues stay open.

All eight saved lamp frames fail the tread's strict orthogonality contract. Read-only LOD0 frame-audit01.json distinguishes12degenerate saved rear vectors and skew in valid vectors (minimum absolute binormal alignment roughly0.00155for head pods). This does not prove original rendering invalid: the original can use a non-orthogonal saved basis directly. Actual pilot uses MikkTSpace for all eight pods and logs each fallback. Original lens covers save NormalMapScale0 versus pod1; runtime parameter/vertex controls remain unresolved, reinforcing the decision to keep cover normals separate.

Private lamp-reflectors01/{checks01,pixel-scope01}.json, static01/controls.json, motion01/{controls,parity}.json, rgba4k01/validation.json, off-compat01/validation.json preserve evidence. Four negative CLI cases pass with valid argument names; first attempt used nonexistent graphics mode legacy, so it stopped at the graphics parser rather than testing the lamp guard. Failure retained; retry uses baseline, plus wrong model/LOD and invalid mode. Rust1.99.0/Bevy0.19.1/wgpu29.0.4; no new tools or original writes.

Separate launchers/Play GRID Graphics Lamps DLAA.cmd selects combined plus the already established paintgain0.5/moving1024probe. Immutable local/graphics/lamps-9e160be contains matching runtime/full NVIDIA license/notices/guide/build manifest. Previous normal/DLAA/reflection launchers and binaries, plus peer note, are hash-guarded unchanged. StandardMaterial remains visible to damage/reset, but no new destroyed-lamp visual acceptance is claimed from these undamaged movement cases. Next: investigate rear lens appearance and original alpha/part-state response without faking constant emission; preserve current accepted paint build independently. (The launcher and its pinned build were removed on 2 January 2027.)

Exact installed primary600tick nativeDLAA smoke passes with eight selected pods, linear normal upload, movingHDRprobe/GPU readback and temporal audit without SDK environment. Evidence C:/Dev/Reassembly/local/graphics/lamp-delivery-smoke01/validation.json.

## Rear cover follow-up: source alpha and control linkage (20 October2026)

Further read-only research keeps the delivered9e160be pilot unchanged. The glass part-state vertex program is byte-identical to the pod vertex program (binary SHA77d0aea13dda09bbf20eba8437651c484a426ad17ca9a9a9a3c8ce1969ceb246; assembly36cda6fb…b64ca7). This proves shared selected code, not active runtime variant/vertex state.

Actual Ghidra xrefs of NormalMapScale reach the generic car feature selector61b2e0, a second selector61b730 and material replacement96e430. In61b2e0, missing TNormalMap or scale<=approximately0.0001 clears feature bit0x2; its table chooses generic car_di_* names. Important boundary: this establishes a generic selector, not that the dedicated car_light_glass group goes through it. Therefore the saved lens scale0 alone is not proof that lens normals are inactive. Earlier commentary's selector observation must be read with this limitation. Do not apply that hypothesis as a new global material rule.

GhostCarValues has a static registration/initialization patha14540 supplying(1,1,1,0), plus a distinct all-ones registration. This is not a captured live draw uniform and must not be assumed universal. PartStateDefault writer901f10 forwards its caller's scalar along with the Parts/PartsState vectors; it is not a constant emission-on default. These findings explain why correct original cover colour/alpha requires actual state/control linkage, not only diffuse/roughness. CPU/fragment alpha formulas still cannot be transplanted with guessed controls. Private control-refs01/{address-refs,contexts}.tsv, control-pack01/three containing functions, selector-strings01.json preserve actual evidence. Pinned private PE remainsaac46…4514; Ghidra12.1.4 read-only/noanalysis,768MiB/oneCPU, existing project/runtime, no install.

Pixel-ray investigation of the rear comparison finds Rear Lights Glass first and a rear pod behind it at both white/red sample points. White cover distance2.57746m versus pod2.62895m; red2.61945m versus pod2.70694m. This is CPU geometry identification, not proof of GPU visibility, transparency or exact coverage. Interpolating the actual selected triangle's source UV and decoding the base BC3 atlas independently gives approximatelyRGBA(252,253,252,42) at white UV(0.92881,0.47862), and(236,26,35,112) at red UV(0.94413,0.63830). Texture size1024x512, general-bank SHA8bf605b1afbfcd8ca93581a7f5181c30086fe7a2f5016492af273c13453e277e. This is a base-level bilinear sample, not actual GPU mip/filter/lighting output.

Thus the white cover region is intentionally nearly plain white in the purchased diffuse atlas with partial alpha, rather than proven missing texture. Pod-only changes cannot fully settle its appearance. Do not arbitrarily multiply opacity or add constant glow: the original combines source alpha, reflection/specular and state controls. Next candidate is a separately isolated lens response comparison, using these source UV/alpha observations and explicit active-variant uncertainty; current opt-in pod improvement remains available. Private layer-rays01/rays.json, cover-alpha-audit01.json, source-lights-base01.png and reproducible private scripts retain evidence. Original shader listings and atlas remain ignored/private.

## Independent cover pilot, awaiting visual validation (G189)

--lamp-lenses controls the four player Head/Rear Lights Glass draws separately from --lamp-reflectors. DefaultOff retains delivered pod-only behaviour. Plastic PBR trial uses IOR1.58, reflectance sqrt(F0/0.16), roughness0.045, metallic0; authored approximation, not a translation of original saved Fresnel controls. Source diffuse, alpha/alpha mode and emissive remain unchanged. Normals use the same purchased linear atlas through the portable upload helper; selected cover frames use explicit geometry/UV Mikk fallback when saved frames fail strict orthogonality. Normal/PBR/combined are separate comparison cases. StandardMaterial remains visible to existing damage/reset code, but runtime destroyed-lamp behaviour has not yet been validated. No new build is promoted before actual captures and required checks.

Owner's saturated-red versus pink rear-body observation is a separate material/lighting/tone-mapping comparison item. Original overview/frame-0050.000.jpg shows saturated red but differs in camera, light, grading and rendering. Do not attribute it solely to yellow grading or alter global colour without isolating these factors.

## Cover comparison outcome (G189)

Frozen02144cf, executable SHA87a94db6c1471259102dc7c9a9fa2743edc38ae0c06213b9866920239a56e6ad, builds6m26s/onejob.775resource tests and both workspace releaseClippy configurations pass; canonical F455 and quick24/24 pass with archived unchanged-core tools. Eight real static SMAA comparisons at1920x1080 retain podCombined and vary cover mode. Front/rear native crops show only small differences; the rear plain white region remains. Do not promote this to an installed visual upgrade: defaultOff, previous delivered9e build and all launchers remain. One static rearOff image is byte-identical to9e podCombined. Enabled full-frame differences extend beyond the lamp crop, so material-selection tests must not be described as broad pixel invariance.

Native4K/DLAA forcedRGBA8 succeeds,12selected draws, zeroBCassets and actual moving-probe GPU readback; full image inspected. Desktop portability control only, no phone-hardware or BC-pixel equality proof. No new motion/damage acceptance claimed for this non-promoted pilot. Four CLI guards reject; initial diagnostic's wrong error-text expectation fixed, original failure retained. Private lamp-lenses01 checks/static/4K/core/off-compat evidence preserves the result.

## Dedicated lamp state writer linkage (G190)

Actual PE literal candidates and Ghidra references now link car_light_glass(D0DBF0) and car_light_pod(D0DBE0) to dedicated8FC9F0/9024C0 handling;903260 also references pod. These are distinct from generic61B2E0 material-feature selection.9024C0 resolves both group objects, builds separate per-group override/default collections, then calls901F10. That writer supplies PartStateDefault and the three Parts/PartsState vectors.907500 orders supplied values and selects a most-repeated contiguous run as the fallback, retaining its existing +0x110 field if no values exist. No live chosen default, part list or final emissive/alpha interpretation has been measured; do not convert this into a guessed constant lamp emission.

The inferred pseudocode has ABI/type ambiguities, so bounded pinned-PE Capstone evidence independently checks the writer:901F10 loads the floating argument, forwards it to the PartStateDefault scalar writer and forwards vector arguments separately. Caller/group dispatch is a static linkage, not a captured active draw. Private C:/Dev/Reassembly/local/graphics/lamp-state-default01/instructions01.json records exact instructions without publishing derived source.

8FC9F0 tests both lamp group names before binding the exact TDiffuseCrackMap key.903260 supplies VDParts/VDPartsState to observed pod and other selected groups; this does not prove cover deformation equivalence. Original light covers therefore need correct state and crack-map treatment in addition to geometric surface response. The current StandardMaterial approximation intentionally leaves source alpha/emission alone. Next inspect source part identifiers/inputs and capture active values before writing a replacement shader.

Private lamp-lenses01 selector refs, containing-function output, state-default functions and state-key-strings02.json retain evidence. Existing Ghidra12.1.4 uses readOnly/noanalysis/oneCPU/768MiB against pinnedPEaac46...34514. A first ASCII read included binary objectD0D8FC and failed; retry retains its escaped bytes but that address is explicitly not claimed as a string or asset path. Other keys resolve to PartStateDefault, Parts/2/3, PartsState/2/3 and VDParts/VDPartsState variants. No original code/assets published, no shader/runtime defaults changed in this research step.

## Saved part IDs and selected vertex state lookup (G191)

Independent purchased PSSG stream audit finds12pod/cover draws/1646vertices, each draw with one constant finite integer SkinIndices float. Exact IDs/counts/source hashes remain private in lamp-lenses01/source-part-id-audit01.json. In the already selected mask1 vertex program, floor of this input addresses the matrix palette while the full value is compared exactly against Parts/Parts2/Parts3. Ten slots are actually read (4+4+2), matching the observed CPU override capacity; unmatched vertices use PartStateDefault. Thus per-section state has a saved identity that can be preserved and connected, rather than guessed from vertex colour or a global emission toggle.

This is saved-data/selected-code evidence, not proof active uniforms or every variant is identical. Do not equate these identifiers with arbitrary damage indices or assign brake/reverse/headlight meaning before tracing CPU inputs. The next implementation requires section semantics and actual state values plus optical/alpha validation. No new shader/default/install change in this read-only step.

## Executed source fades and named lamp sections (G192)

The unchanged source9024C0 function now executes on owned render/vehicle buffers with an empty material/draw graph.384authored single-update cases cover zero/negative and30/60/300virtual-frame dt, headlight flag, brake, reverse, varied initial states and caps.1536fade/output words exactly match explicit-f32 calculation and a second original run. The whole mapped image, vehicle/material buffers and render bytes outside the four fade scalars remain unchanged. This is not a live-uniform, damage-gate, rendering or measured-display-FPS test. Five malformed controls reject without output.

Recovered normal fade step is20*abs(dt). Three states independently approach their caller caps when headlights/brake/reverse are active and zero otherwise; a combined head+brake state clamps to2. Caller9F6B70 supplies caps from its +5C/+60/+64 fields; actual semantic names/values still need tracing. Static broken-record state2 overrides a selected section to-1; the empty-graph numerical controls do not execute this override. Source vehicle brake+E20 and reverse+196C==9 have existing independent engine meanings.8F5940/8F59B0 test reachability along part ancestry, so they must not be replaced with an arbitrary damage-number threshold.

Saved source IDs join all12draws to actual joint names: front pod/glass; rear plain, brake and reverse pods plus brake-glass. Exact table remains ignored/private. The current damage presentation already groups these source names, which supplies a potential state hand-off but not proven live intensity. General-bank lights_on literal is an emissive resource candidate, not confirmed sampler binding. Initial wrong-node SHADER/SHADERGROUP searches were empty; corrected SHADERINSTANCE query finds all4lamp materials with saved constant inputs, no saved texture bindings. This does not mean the runtime lacks emission.

Reproduce numerical proof with tools/build_lamp_fades_probe.cmd, then tools/validate_lamp_fades.py --source <pinned private PE> --probe local/graphics/lamp-state01/lamp-fades-validated.exe --out local/graphics/lamp-state01/<new-directory>. Request/output evidence must stay private. Final native SHA49c8732623c02cef76caa1a452a7177b56d91d060df72af202ad99515f53354a; private fades-final02/probe-artifact01 retain hashes/compiler/commands and outcomes. Existing MSVC file19.44.35229.0, Python3.12.14 and Ghidra12.1.4 reused; no original installation or saved analysis modification. Source ABI independently inspected through bounded Capstone instructions. Next recover caps/emissive binding before enabling per-section lighting; no new runtime default or delivered build in this step.

## Constructor caps and confirmed emissive association (G193)

Unique owner fields +12A0/+1CD0 lead to constructorA135C0 and manager setter9FDD80. Constructor initializes head/brake/reverse caps at +5C/+60/+64 to0.7/0.7/1.0; exact constants and bounded source instructions independently checked. These are constructor defaults, not captured immutable runtime settings. Earlier same-offset stores in joint transforms/environment records are unrelated and explicitly rejected. New native control matrix includes the actual default triple:576cases/2304words exactly match original/repeat, unchanged whole image and non-output owned buffers, five malformed requests reject. Final evidence lamp-state01/fades-final03, same checked helperSHA49c873...53354a.

The previously recovered general-bank table/conditional9CAC70->9CA780 consumer supplies stronger binding evidence than the texture name. Independent exact PE reads atD14DC0..D14DF0 show _lights_on. -> TEmissiveMap for both pod and cover groups plus matt. No active callback or shader uniform is captured. General bank contains actual high512x256BC3/9mips and low256x128BC3/8mips emissive atlases with saved gammaRemap0; do not equate these saved flags to proven runtime sampler gamma. Selected source fragment gates added emission by positive section state and crack sampling by negative state. This is a concrete input contract, not full original HDR/alpha/colour response.

Next optional renderer stage should preserve source joint selection, the confirmed fades/default caps and damage gates, upload through texture_upload helpers, and label any Bevy intensity/exposure adaptation as authored. Validate brake/reverse/off, reset/breakage and DLAA4K before updating an optional build. No runtime/default/delivered change is made in G193. Private constructor/owner/instruction/binding metadata and rejected candidates retain provenance; no original shader listings or texture assets enter public source.

## Validated optional section-signal build (G195)

Source4faf708d, private exeSHAd58b09139167cf9b303e571ce85b040bdf52df54ceb3797dda555c56bde5fcb1,3m22s/onejob. Six new regressions pass, complete781resource tests/0failed/0ignored, both workspace releaseClippy, canonicalF455 and quick24/24 pass (archived unchanged-core tools). New --lamp-signals is defaultOff; Live reads daytime player brake/reverse only, with forced brake/reverse/headlights diagnostic modes. Restricted to enhanced layered LacettiLOD0/Donington. Each source section receives its own material clone, preserving original diffuse/alpha/normal properties and excluding shared-model opponents. StandardMaterial/damage/reset remains in charge of cracks; a read-only smashed-cluster gate suppresses emission. This does not implement the original full linked-ancestry gate or shader optical response.

Eight front/rear native1920SMAA controls show distinct source atlas regions activating. Off rear samepose is byte-identical to old9e. Emission/bloom changes pixels outside lamp crops. Both initial audit500 and added lit audit540 off/live nativeDLAA30/300virtualFPS pairs have equal physical exits and byte-identical sampled motion/depth/header data. Actual source brake events520/521/522 reach0.32/0.64/0.7 and595..597fadeoff. Render integration uses FixedUpdate; original full frame-loop timing is not recovered. No measured-display300FPS/zero-ghost claim. Native4K forcedRGBA8/DLAA passes zeroBCassets/12sections; not phone hardware or source colour equivalence.

One constant-steering1200tick impact smashes frontleft at104/0.111m without crash. Two useful views initially obscure the lamps behind the barrier; opposite raised180tick view shows broken/dim leftlamp while right remains lit. This is one authored visual damage case plus unit reset/gate controls, not exhaustive original damage/ancestry equivalence. Short diagnostic retries first inherited audit500 and motion500,30 beyond180ticks, correctly rejected before graphics; remove both for short view. No renderer defect inferred from those guards.

Paired60frame nativeDLAA virtual30FPS sequences cover first brake on/off at1280x800. A partly HUD-overlapped upper-right-lamp ROI has p99code difference37 when lit(tick593),5nearoff599,2at606 and1at624(initialmax1; finalmax4). Residual differences do not isolate display latency/bloom/temporal history and are not complete lamp-region or zero-ghost acceptance. The existing antenna/asphalt temporal issues remain open. Replay signal history, nighttime headlight beams and exact source HDR/alpha/sampler-gamma adaptation are not implemented. Raw-linear atlas plus exposure-independent Bevy emission is explicitly authored.

launchers/Play GRID Graphics Signals DLAA.cmd is separate from unchanged existing builds and selects --lamp-reflectors combined --lamp-signals live (lens normal/PBR pilot remains Off). Immutable versioned lamp-signals-4faf708d includes pinned runtime, full NVIDIA licenses/notices/guide and manifest. Exact C:/Dev/Reassembly path smoke passes600ticks/nativeDLAA/12sections/actual braking/probeGPUreadback/lit audit without SDKenv. Private lamp-signals01/{checks01,off-compat01,pixel-scope01,delivery02}.json, static01, motion01, lit-audit01, rgba4k01, damage-trackside01 and paired brake-transition folders retain evidence. Public source/launcher may be merged from the graphics branch separately; primary delivery adds only versioned private files and the matching launcher, no peer source edits. If main integration reports an untracked launcher conflict, compare its bytes with this branch before resolving that duplicate; keep versioned local builds. Owner live acceptance remains pending. (The launcher and its pinned build were removed on 2 January 2027.)


20 October2026 owner live check: separate Signals DLAA build brake and reverse brightness reported natural. This accepts that appearance in the tested run; unlit covers, source HDR/alpha optics, full damage ancestry and nighttime road beams remain separate unfinished items.


## Shared general-bank matcher and sampler contract (G372)

The pinned static PE resolves matcher slot0xD158C0 to0xA171A0 and binding
visitor slots0xD16ED4/0xD16ED8 to0x9CA470/0x8ECAD0. A shared-master read-only
batch returned decompile misses for the first two and a return1 post-callback
for the third; bounded existing Capstone reads, not the wrapper exit status,
establish the missing callback semantics [D].

0xA171A0 admits a typed texture resource, then calls the already documented
strstr0xA66880 on its name and supplied suffix. Matching is case-sensitive
substring search, not a filename formula or ends-with rule. A match saves the
resource and stops the bank enumerator. Native duplicate-bank order remains
unknown. The owned adapter may safely accept a unique match and explicitly
report an unsupported ambiguity rather than invent source ordering.

0x9CA470 uses mode0 for all graph nodes, mode1 for names containing int_, and
mode2 for names without that case-sensitive token. It visits the admitted
node's materials and calls wrapper0xA66780 (__strnicmp) for strlen(filter) bytes:
material matching is a case-insensitive PREFIX, without an end/boundary test.
ASCII-insensitive prefixes cover observed IDs; unobserved CRT locale behavior
must not be replaced with unrestricted Unicode folding. The five source
filters Head Lights Pod, Rear Lights Pod, Lights Pod Matt, Head Lights Glass
and Rear Lights Glass associate the common _lights_on. resource with
TEmissiveMap. A shader-group-only selector would admit unrelated brake discs
and grilles.

The actual setter call uses the material+0x2C collection, sampler name, owner,
resolved texture, lookup start0 and source descriptor0xE54754.
0xB9EBB0/0x4B23A0 require a declared exact case-sensitive full sampler name.
0xB9E9D0 requires definition kind3, then calls existing
ParameterEntryStorageResolve0xB9F090 with create=(texture!=null).
Missing definitions/backing remain errors; a nonzero texture can request a
missing pointer-entry allocation. The value dispatcher0xB9E2A0 records kind,
subtype and assignment serial before its descriptor-copy leaf. Its resource
ownership implementation is not ported by this association contract.
0xB9CC90 refreshes packed material state/sorting identity. The visitor ignores
the setter status before marking its flag, so that flag is not proof of a bind.

The installed-data census covers44 models and176 high/low geometry/general
packages. Each of88 general banks contains exactly one case-sensitive
_lights_on. TEXTURE candidate; high/low IDs agree, without assuming image-byte
or bank-policy equality. The five filters select404 material records. A fresh
case-insensitive pass adds no aliases. Every selected material declares one
TEmissiveMap texture input (serialized ordinal16 here, never a lookup shortcut)
while all have zero saved texture inputs. These are runtime table associations,
not saved SHADERINPUT values. Discs is an excluded light-pod-group material in
all88 geometry packages; Grills in22. STK has no matching source role despite
having an atlas. Several high/low material sets differ; do not synthesize an
absent low-LOD role.

Light-named joint descendants are not a glow selector either: actual serialized
MATRIXPALETTEJOINTNODE names use x0_ through x4_ and42 suffix variants; S15 has a
low joint name ending in a tab. Related draws include ordinary body/trim/discs.
Do not trim source IDs or equate their names to the native graph callback.
Per-section palette IDs, positive/negative PartsState, live all-slot activation,
intact/cracked material families, LOD/reset/replay, gamma and radiometry remain
separate tasks. This source contract alone neither lights cars nor completes
night rendering.

Private evidence: local/graphics/lamp-binding01/source-callbacks01/ and
local/handoff/drafts/lamp-binding-contract126/, lamp-bank-census127/,
lamp-declaration-role128/. No original process/window, asset copy or source
binary was modified.


## Owned association adapter and existing consumer (G372)

The shared lamp_association module retains source package/group, separate
namespace and actual general-bank IDs before the loader merges them with
livery textures. It requires the five source prefix rules and an exact declared
texture sampler, and accepts a unique source-substring resource. Missing,
wrong-case, wrong-type and ambiguous inputs remain explicitly unsupported.
There is no filename synthesis or model whitelist in this adapter.

High package associations are retained in the normal loader and consumed by
the existing optional pilot's atlas lookup. The pilot's old player/Lacetti,
twelve-section, LOD0 and daytime controls remain; they are not the intended
final all-car activation path. The adapter-selected DDS is byte-identical to
the prior pilot fixture. Low associations retain their own geometry/bank
provenance and are not uploaded or substituted into existing high handles.
The common bounded resource reader is reused.

Combined-feature Clippy and ten focused tests pass: four actual-PSSG parser
controls, the purchased88-package/404-material association fixture, and five
lamp-signal controls including576 source-fade cases and the DDS identity.
These are CPU association/consumer checks, not new GPU glow or native sampler
gamma/radiometry proof. Source section-state/activation and owned intact/cracked
handle-family work remain open.

## Semantic sections and saved palette identity (G373)

The source render-record builder0x008FC9F0 reads five semantic-part tables
at0x00D0D270/0x00D0D2A0/0x00D0D2D0/0x00D0D300/0x00D0D330. Bounded reads
confirm twelve DWORDs per table: six records with two members each. Their
ordering agrees with the existing source-derived damage grouping. The front
records cover three left and three right sections; each rear role table orders
left/right, second left/right, third left/right. Semantic part enums select
nodes through the per-LOD table at context+0x4B0; they are NOT palette IDs.
For example, a selected rear section has semantic enum143 but saved palette63.
Do not substitute enum values or array positions for shader identifiers.

The serialized-class route now closes the identity boundary structurally [D].
Registration0x00C80530 associates MATRIXPALETTEJOINTNODE with factory0x00BBCB00
and descriptor0x00F64900. Property table0x00E54EBC registers jointID using key
storage0x00F647F0. The factory initializes field+0xF8 to-1 and installs table
0x00D48320; its+0x0C entry points exactly to reader0x00BBC6C0. That reader
passes the registered jointID key and destination this+0xF8 to the property
reader, returning status6 when the required value is missing. Writer0x00BBC650
uses the same key/field. One shared-master read-only decompile returned MISS;
registry, vtable and aligned instructions establish this result, not pseudocode.

The already recovered0x009024C0 takes this field from selected runtime nodes,
converts it to float and supplies Parts IDs. The selected vertex program uses
floor(SkinIndices) for its matrix lookup but compares the full saved value
against Parts. The current rigid draw reader already requires all saved
SkinIndices in a draw to equal the parent jointID. Retaining that checked
integer would preserve the existing accepted identity without parsing names
or assuming mixed per-vertex sections. No live-uniform or weighted-variant
compatibility is claimed by this structural proof.

Source state ordering also matters: ancestry failure zeroes intensity first;
a broken physical cluster then overrides its present sections to-1. Pod and
glass collections have separate modal defaults and at most ten nondefault
exceptions. The comparator's tie ordering remains unresolved. Per-slot input
contexts are real source objects; a model texture namespace is not a car-slot
state owner. Semantic-node table population, live activation, intact/cracked
handle ownership, LOD, reset and replay remain required before general glow.
No suffix whitelist, tab trimming or universal material-wide state replaces
these missing joins. Four extra source entries have an unresolved role and
are not silently classified as normal lamps.

Private evidence: local/handoff/drafts/lamp-section-identity131/ and
lamp-table-writer135/, with pinned PE SHA256
aac46a6449522e26ddd1f8b0cf1a6075852e4aeecd97b7d121453c5ce4f34514.
No original process, window or game asset was changed.


## Shared semantic table producer and consumed rigid sections (G376)

The previously missing producer is0x008F87C0, called through0x008F89D0 before
lamp render records are built. It clears234 semantic rows with eight LOD cells
per row, forms exact x%d_%s names from the original catalogue, and stores lookup
results in the cells consumed by0x008FC9F0. Comparison0x008F4EE0 uses full,
case-sensitive NUL-terminated names. It neither trims trailing bytes nor folds
case. All60 lamp(ID,name,role,cluster) records in the owned catalogue were
independently compared with the five raw source tables and all catalogue
pointers; zero mismatches, including every variant/channel.

Root initialization was already researched in [CAR_LOD](CAR_LOD.md). The joined
0x00900560 path groups named nodes, updates coarsest/finest slots and attaches
nodes through0x00BA1280. Attachment prepends, proving runtime+0x30 first-child
and+0x34 next-sibling. The name lookup checks current, recursively searches
next-sibling, then descends first-child. Serialized Tree preorder is not a safe
substitute for choosing among duplicate names. The other loader convention and
all native mutable topology/class-copy behavior are not ported by this adapter.
Missing individual roots do not automatically borrow another available LOD;
the source's top-node fallback applies when no roots exist in its selected range.
The lamp table has eight cells per semantic despite a larger root array; the
owned selected-bundle adapter rejects unsupported LOD bounds.

The new lamp_sections reader reuses actual Tree/Mesh/Draw objects for an explicit
selected MATRIXPALETTEBUNDLENODE. It requires a unique exact full-name node,
MATRIXPALETTEJOINTNODE class and saved integer palette ID, then verifies that
actual draw SkinIndices agree with that ID. Duplicate/wrong-class identities
refuse; absent names stay absent, including unmatched trailing-tab variants.
The stricter unique-match rule is labelled as selected-bundle admission rather
than a claim to reproduce native duplicate traversal.

Existing lamp-association packages retain section records by raw draw/joint/
material identity with their numeric ID, role, cluster, node, bundle and LOD.
Namespace changes affect material/resource lookup, preserving raw source IDs.
The exact G372 declared-sampler/general-bank association is a separate admission
gate. Metadata errors remain explicit and do not reject otherwise supported
normal car loading; the requested lamp pilot refuses unavailable metadata.
High and low packages retain separate provenance and section availability.
No inert numeric field or unrelated cockpit constructor changes are needed.

The existing pilot consumes this join before its old section/channel controls.
Admission is computed before draining source parts and cloned per placed entity.
Player/Lacetti/LOD0/twelve-section restrictions and authored optical policy are
retained. This stage does NOT generalize glow, mutate shared/cracked materials,
change fades, light activation, LOD selection, shaders or normal visual defaults.
Per-slot/family-owned material handles and damage/reset/replay remain the next
functional consumer work. Accepted rigid draws can eventually consume signed
section states per draw as an explicit adaptation, without pretending to copy
the original modal-default/ten-exception shader packing.

Source evidence: local/handoff/drafts/lamp-semantic-producer141/,
lamp-root-closure142/, lamp-section-map144/ and lamp-catalogue-audit145/.
Actual combined-feature Clippy and29 CPU regressions pass at
local/graphics/lamp-section-map01/cpu02/. The actual purchased census covers
88 packages,264 bundles and2592 rigid sections, with zero failures/ignored tests.
Existing atlas DDS identity and temporal regressions also pass. These CPU checks
establish neither new emitted light nor rendered compatibility; a fresh artifact
and required publication gate remain separate.

Independent review found that a refused LOW mesh/present-bundle read could look
like valid empty section metadata. That status now stays unavailable while the
existing geometry fallback is preserved. A real low-loader synthetic-PSSG test
distinguishes legitimately absent bundles from present unreadable ones.


## Actual request writer and the flagged-context qualification (G377)

Setter0x008F56C0 writes the supplied byte to render-context+0x32B0, initially
false. Actual-slot wrapper0x00A04D40 and all-context wrapper0x00A08DA0 call this
same setter. Static marker settings and night activation therefore target the
same lamp request field. The night path derives a strict positive request from
its elapsed-minus-delay value and separately clamps projector intensity; copying
a normalized projector weight is not the source boolean contract.

Before that test the source clears the delay for the first context selected by
0x0099C0A0. Related0x0099C0D0 returns its actual slot or-1; uniqueness is not
required. The selector uses context+0x128C. Its sole direct store is in
0x00A14540; the actual caller transfers VehicleManagerPlugin+0x1C0[slot] under
load-completion gates. The upstream byte's typed meaning remains unresolved.
Do not rename it player, camera owner or high-detail loading just from these
uses, and do not silently substitute slot0 or a model namespace.

The app's live cameras currently sample the actual driving runtime; an authored
adapter can resolve that reference to a field slot. This is not proof of the
native flag's identity. Replay/static/unknown ownership must remain qualified.
Owned intact/cracked materials, opaque batching and low-LOD readiness remain
required for a general emission consumer. These source results introduce no
activation, gamma or intensity default. Private evidence: lamp-activation-writer147/,
lamp-focus-adapter148/, lamp-focus-flag151/ and lamp-state-ownership146/ under
local/handoff/drafts/.


## General signal ownership and load-flag producer (G381, in progress)

The final signal candidate consumes the shared exact section/bank receipt on
player, high opponent and low opponent spawn paths. A raw bank is keyed by its
actual source path and resource ID; LOW metadata never silently reuses HIGH
pixels. Actual DDS bytes are read/prepared before startup and uploaded through
the existing portable image helper after device selection. Model/route/12-part/
LOD0 signal gates are removed from this optional path; separate optical-pilot
restrictions and normal signal default Off remain. This is not an ordinary
night-rendering completion claim.

Each admitted entity owns its intact/cracked material families and each actual
field slot owns its fades. Ownership is established before source-bank/state
readiness: a damage clone can inherit lit emission, so returning early before
adoption would leave that incoming cracked material lit. Only the owned clone
is neutralized; shared source/cracked cache/Original are preserved. Existing
compacted damage-layout membership lookup is used, never source cluster ordinal
as a vector index. Broken is retained as a signed state but projects dark in
this StandardMaterial adaptation, not original negative-shader parity.

An additional cross-resource requirement emerged in review: cloning material
fields does not copy the material-ID keyed reflection Response registry. Owned
handles must inherit the exact canonical/Original response, including cached
and pending-image states, or existing overlay follow removes their overlay.
The correction remains in lamp-owned production code; shared reflection files
supply only cfg(test) construction and an actual attach/project/follow regression.
No reflection coefficients, probe/CSM/cockpit or batching algorithm is retuned.
These final alias changes still require current CPU and GPU checks.

Initial general candidate Clippy and18 selected CPU/ECS checks pass, including
production batcher registration and actual44-model selectedHIGH0/LOW2..5 source
admission:1927 sections,86 actual admitted banks. Those are purchased metadata/
DDS and CPU lifecycle facts, not render-world readiness or all-view draw proof.
Source sampler/gamma, mutable source caps, native ancestry/negative branch and
historical replay signal state remain qualified. Ordinary and LeMans clock
owners are consumed, never advanced twice by the signal system.

The native special-load flag producer is now less opaque: callback0x8F3060,
store0x8F3111, copies positivity of the 'call' resource's userdata integer1 into
plugin+0x1C0[userdata integer0]. Existing0x6138D0 builder/0x613D90 comparison
and0x614C93 submission form the SAME loader vector as [actualslot,
load_descriptor.field_1C==2,fieldcount,...]. The purchased car_loader.xml call
entry uses parameters1,2,3; its bytes match the retained cached XML. High LOD
is not equivalent: its selection also admits descriptor1 with graphics-mode2,
whereas this flag requires descriptor2 only. The same flag gates interior load.
Its symbolic descriptor role and conversion to the current Runtime identity
remain unproved, so do not rename it player/camera/highres. The source flag's
path through0x8F171F/0xA14540 to+0x128C is structurally linked; no guessed focus
delay override is introduced into the current engine activation adapter.

Evidence: local/graphics/lamp-runtime01/ and private lamp-stage-a156/,
lamp-stage-b157/, lamp-focus-producer158/, lamp-current-independent-review162/
and lamp-reflection-alias163/ under local/handoff/drafts/. Default and broad
night/source-radiometry acceptance await actual final validation.

## Default in every race (F1859, 25 December 2026)

Main, brake and reversing lamps now follow the car in every driven race, day or night, for the player and the opponents (`lamp_signals::Mode::of_race`). The statements above that the signals are optional, off by default or limited to one car describe the pilot of October. Replays show them since F1882 (REPLAY.md 3.2).

Measured against the original on 26 December 2026 (its run of that night, Toyota Supra, chase view, the brake key held for 1.1 s; mean 8-bit RGB inside the four inner red lamps, two reversing lamps):

| | original | DRIG |
|---|---|---|
| Donington, not braking | 76 59 59 | 73 60 59 |
| Donington, braking | 146 99 87 | 140 94 83 |
| Donington, reverse gear | 140 144 139 | 135 139 135 |
| Shibuya, not braking | 248 167 125 | 249 165 124 |
| Shibuya, braking | 255 236 188 | 255 237 186 |

The third brake lamp lights with the others. The handbrake lights no lamp in the original (all three tracks), and the brake lamps are dark in reverse gear with the brake key held.

The signal's shader code (`lamp_signals/display.rs`) is compiled only for materials with a negative `emissive_exposure_weight`, through a key bit in the vendored `bevy_pbr`. When it was part of every standard material, it cost the card 0.4 ms a frame at 1440p.

## Lamp parts outside the lamp joints

Parts with the pod program (`car_light_pod.fx`) can hang on other joints: the
Lamborghini's middle lamp is on `x0_light_brake_glass_bl`, the flat
white part behind the Spyker's four rear lamps is on `x0_canopy_bl`. `0x009024C0` keeps a list of the car's lamps: every
`*_pod_*` joint with its value (main lamps 0.7, brake, reverse, combined) and
the four brake discs (0 when cold). A broken lamp is -1. Every other part with
the pod program takes the **most frequent value** of this list (`0x00907500`):
the values are sorted in ascending order, the longest run wins, and of equal
runs the first, the smaller value [D].

So such a part glows only on a car where the lit lamps outnumber the dark ones
and the discs. Joining the glow map's lit texels with these parts over all cars
gives four: `lam` and `spk` plainly, `gtr` and `rx7` on a few triangles.

The port does the same (`lamp_sections::Signal::Shared`,
`lamp_signals/runtime.rs` `most_frequent`, F2213). It counts the
discs as dark also when they are hot; a hot disc's own value only shortens the
dark run.

A recording of the original (Spyker, Le Mans at night) shows the white rims this
gives around the rear lamps [O].
