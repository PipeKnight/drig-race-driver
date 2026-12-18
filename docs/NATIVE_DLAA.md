# Optional native-resolution DLAA

For the current Windows package see [player setup](PLAYER_README.md). DLAA and all four DLSS presets now share the [antenna and glass motion corrections](GRAPHICS_DLSS_QUALITY.md#antenna-coverage). The notes below document development builds.

19 October2026. Owner prioritizes a clearer DLAA experiment; TAA is considered soft but playable/close to the original. Installed graphics3362/c1052 still uses SMAA Ultra. Native DLAA now runs in the separately installed optional7569901 build; the ordinary3362 build remains unchanged. Initial implementation notes below are historical; verified controls and remaining limits follow them.

## Implementation candidate

Optional grid-app feature `dlaa = ["bevy/dlss"]`, built alongside `paint-specular` for the dedicated experiment. Bevy0.19.1 selects dlss_wgpu4.0.0/wgpu29 and SDK310.5.3. Ordinary/phone builds do not enable the feature. New lock entries include Bevy's weak optional Solari metadata; cargo tree shows no active bevy_solari dependency for this feature set. No ray-tracing pipeline was enabled.

`--aa dlaa` originally required enhanced graphics. The maintained menu launcher described below adds a separate baseline camera path; both require a feature-enabled native build. The main ViewerCamera receives DlssPerfQualityMode::Dlaa only when Bevy reports SDK/device support. Otherwise it receives SMAA Ultra and logs that effective fallback. Menus and probe/shadow cameras do not receive DLAA. A stable authored custom-engine project UUID is inserted before DlssInitPlugin in every shared DefaultPlugins group, including menus; no account credential or registered numeric NVIDIA application ID is claimed.

Initial history resets explicitly; subsequent camera-view changes, decreasing physics ticks/restarts, large view jumps and rotations request reset. No CAS/sharpening, exposure, material, RGB texture, camera model, simulation or frame-generation changes. Bevy handles jitter, inverted depth and motion-vector conversion. A render-world readiness check requires equal input/output sizes and actual depth/motion prepasses after the completed render schedule; offscreen successful PNG exit waits for this state. Actual GPU readback/moving frames and clean native completion are still required before acceptance. Context/dispatch failures remain test failures; startup support fallback is not a promise to recover every driver failure.

## Reused native tools

Private SDK310.5.3 commit982b0d19f9e35fef8e1b3109efa6b95470563866; release DLL SHA8707e53b26c68c606b98bf31c223485ff30d310a261b1a36d48b2eaabc1507ec,54,779,504bytes, validNVIDIA signature. Existing NDK30.0.16248370/libclang21.0.0, staged Vulkan1.4.335 headers, MSVC14.44.35207 and Windows SDK10.0.26100.0. Process-local SDK/include/PATH settings only; no new LLVM/Vulkan SDK installation. SDK/DLLs/licenses/captures stay ignored under local/.

First offline Cargo resolution lacked bevy_solari index metadata. Online resolution downloaded that pinned0.19.1 package and resolved the new bridge/bindgen dependencies; existing dependency versions were not upgraded (lockfile disambiguates duplicate itertools/shlex/rustc-hash versions). Real grid-app all-target releaseClippy with paint-specular,dlaa passes in1m04s including native wrapper compilation. This is not final linking, initialization or DLAA image quality. Logs under local/graphics/dlaa01 plus the initial lacquer01 offline-resolution log.

## Initial verification plan (completed controls below)

Build and archive an exact source-stamped optional executable with the pinned DLL/license alongside it; keep accepted3362 separate. Run Vulkan/RTX static and fixed-clock driving controls with SMAA/TAA/DLAA using unchanged materials/light and no sharpening. Verify the log actually selects/prepares native DLAA and both sizes match; a fallback PNG is not a DLAA result. Collect bounded raw motion/depth and frozen-matrix data at30 and300virtualFPS. Check restarts/cuts and an unsupported-backend fallback. Full resource tests/default+feature Clippy, fresh merged-core canonical/quick evidence and guarded separate delivery follow actual runtime acceptance. No performance optimization or quality claim before these results.

Local authoritative sources: installed Bevy0.19.1 anti_alias/dlss/{mod,prepare,node}.rs, bevy_internal/default_plugins.rs, and dlss_wgpu4.0.0 README/build.rs. The bridge's [pinned README](https://docs.rs/crate/dlss_wgpu/4.0.0) specifies the SDK/DLL setup; [NVIDIA SDK310.5.3](https://github.com/NVIDIA/DLSS/tree/v310.5.3) includes its license and programming guide. No vendor source or binaries are committed.

## Verified native run at source7569901

The release executable linked in7m27s (SHA091f108132ebbf4be6af00fa4cd11586b1b9a1b04d759211a5a6e9134b37ab1e). On RTX4070/Vulkan driver616.92, requested DLAA reports supported=true and prepares equal1280x800 input/output with depth/motion textures. It completes actual GPU PNG readback and600physics ticks with30 distinct fixed-clock motion frames. Same executable SMAA Ultra and TAA controls also complete; all four physical exit records match across modes. This is actual native-resolution execution, not an upscaled/fallback image or merely a compilation check. No sharpening added.

Full resource tests:767 passed,0failed/ignored across21 harnesses. Workspace all-target releaseClippy passes with paint-specular,dlaa and without optional features. Newly built merged-core tools match F454 canonical SHA7b01ee413dee788ab89aaa1f7e8b345bf4367798cc10618e8fb76512ad7f81cd; fresh24-case quick soak passes. Raw capture at physics tick502/rendered frame241 validates finite bounded depth/motion records and frame-matched matrices.

The separately authored tools/analyze_temporal_audit.py reconstructs world positions using the actual jittered depth inverse and compares raw UV velocity to unjittered current/previous rigid transforms. For conservative opaque upper-body volumes,99th-percentile residual is0.0084pixels for DLAA/TAA and0.0093 for SMAA; nearby static ground is0.056–0.057pixels. These volumes are not object IDs and do not cover wheels, blended glass, damage or all pixels. The measurements rule out a broad missing/sign-reversed rigid-body velocity in this captured chase frame; they do not prove all ghosting fixed or all temporal inputs correct. Independent analytic +X/+Y translations verify16/−10pixel signs/units and mismatched frame IDs are rejected.

Private evidence: local/graphics/dlaa01/{artifact01,controls30-01,identity30-01,temporal-summary30-01,analyzer-sanity01,canonical-validation01,soak-exit01}.json and corresponding logs/raw buffers. First image review shows sharper resolved detail than TAA in places but some detail remains unstable; no claim of universal visual improvement.300virtualFPS,4K, unsupported-backend and guarded separate delivery remain subsequent gates. Installed ordinary3362/c1052 stays unchanged.

## Extended runtime controls

All three AA modes pass600ticks at300virtualFPS with30 distinct motion captures and identical four physical exit records. Each raw GPU audit passes the same conservative volume check. Native3840x2160 captures finish cleanly for all three; DLAA explicitly reports3840x2160 input=output. Native crop review: DLAA preserves fine grandstand/carbon detail better than TAA in these samples and smooths rear-window lines; foliage still differs, and this is not universal artifact-free acceptance. VirtualFPS is a deterministic rendering clock, not a measured hardware frame rate.

Adjacent pinned release DLL works without DLSS_SDK in the process environment. A fresh executable-only private directory without the DLL or SDK variable completes a requested-DLAA600tick capture using the explicit supported=false/effective=smaa fallback. This proves missing-runtime fallback on this RTX/Vulkan setup, not arbitrary non-RTX hardware. An attempted WGPU_BACKEND=dx12 negative control instead still selected Vulkan because the raw Vulkan initialization path is active; its assertion failed and is retained as runtime-path-fallback01.json/log. It is not DX12 fallback evidence, and no unsupported-backend acceptance is claimed.

`launchers/Play GRID Graphics DLAA.cmd` is a separate optional launcher for local/graphics/dlaa/grid-app.exe plus adjacent nvngx_dlss.dll. Defaults1920x1080/DLAA; optional arguments are game-root, resolution, and smaa/taa (dlaa otherwise). It uses source light/sky/number/paint and the same dry terrain defaults, with no extra sharpening, upscaling or frame generation. Ordinary graphics launcher stays on its accepted executable. SDK release DLL/license/guide/full extracted notices remain private and are not included in Git. Camera cuts/restarts have source reset handling; interactive acceptance of those operations is still pending.


Separate local delivery completed at documentation checkpoint53ac4dc: immutable source7569901 executable SHA091f108132ebbf4be6af00fa4cd11586b1b9a1b04d759211a5a6e9134b37ab1e is hard-linked into each checkout's local/graphics/dlaa/ with the pinned release DLL and license/guide/notices. Primary root launcher was added without overwriting any existing file. Hash guards preserve both ordinary graphics executable links, primary normal game executable and the other agent's untracked research note. An additional600tick GPU smoke from the exact installed primary path succeeds with nativeDLAA and no SDK environment variable. The private delivery01.json records before/after guards and paths. Manual logs use local/graphics/manual-dlaa-*.log. No source assets, SDK binaries or captures committed.


Full-lap follow-up at unchanged runtime7569901: pairedDLAA/SMAA6500tick virtual30FPS runs each complete1valid lap91.475311491s,30late motion frames and all four physical exit records match (excluding wallclock). This is the mergedF454 simulation baseline, not the earlier3362 lap. Both logs clean; private full-lap-controls01.json. Separate installed runtime remains7569901 while subsequent surface experiments are developed.

## Open moving-asphalt detail issue

19October2026 owner report and controlled9abb921 comparison identify a sharp car-adjacent asphalt patch in DLAA that is absent with SMAA at the same physical state. This is additional to the thin-antenna issue; earlier sampled temporal acceptance was not universal artifact freedom. See [ASPHALT_TEMPORAL_DETAIL.md](ASPHALT_TEMPORAL_DETAIL.md). Runtime/default unchanged pending an isolated fix.

## Maintained normal-menu launcher (2026-10-28, G325)

`launchers/Play GRID DLAA.cmd` uses this checkout's `target/release/grid-app.exe`, not an ignored experimental copy. Build with `--features dlaa` using the existing private SDK toolchain described above; place the pinned runtime DLL beside that executable. A featureless build with a leftover DLL is rejected by an actual `--aa dlaa --help` parse before the menu opens. No SDK or game assets are committed.

The supervisor forwards `--aa dlaa` through event/career menus into the selected race, including return-to-menu cycles. Saved event settings cannot override that explicit argument. The ordinary `launchers/Play GRID.cmd` is unchanged. Baseline DLAA prepares single-sample HDR colour, depth and motion prepasses on the main camera only; it does not select enhanced lighting, exposure, atmosphere, grade, reflections or material experiments. HDR-path pixel equivalence is not claimed. Runtime support and actual prepared inputs remain logged by the existing native integration; unsupported devices use the reported SMAA fallback.

G325 passes538default release tests/Clippy, combined-feature Clippy/release, and an actual normal-menu→race Window run with11opponents/300ticks and prepared native1280x800 equal-size DLAA. The first observer incorrectly required an absent exit telemetry row; its failure is retained and a separate stored-state audit verifies exact completion/native/menu controls without another GPU run. This is startup/completion verification, not baseline visual parity or all-event coverage. The maintained enhanced `launchers/Play GRID Graphics DLAA.cmd` also uses target/release, selecting the checked base-mip-zero glass profile only for DLAA1920x1080; other AA/resolutions retain glassOff.

## Baseline ground-cover correction (G326)

A matched450tick baseline AA1/default-MSAA4 versus native-DLAA run exposed black grass cards in the latter, despite successful native initialization and identical physical reports. Both runs had zero logged smoke particles, so this does not validate dense smoke. The cause is the ground-cover constructor leaving baselineAA3 on its coverage mode while the camera uses MSAAoff; Bevy falls back to a hard mask. G326 reuses the existing single-sample soft grass-material path for this mode, preserving ordinary coverage/enhanced choices and all grass geometry/shading. 539release tests/default and combined-feature Clippy/release pass. The exact repeated450tick pair removes the black grass-card band in native DLAA; ordinary MSAA4 decodedRGBA is byte-identical to its retained before control, and all189ordered physical reports match both within/across builds. Native and ordinary grass alpha modes are logged. Captures contain no smoke, so this establishes ground-cover behavior only, not dense-smoke or universal temporal stability. LDR/HDR tone placement is a separate observed distinction; no tone/gamma change is included.

## Explicit Windows desktop release (G327)

The ordinary updater intentionally builds without native SDK features. For DLAA, both `tools/update_prototype.ps1` and the coordinator's `tools/release_playable.ps1` accept `-DesktopDlaaConfig C:/absolute/private/desktop-dlaa.json`. The optional path builds desktop features `dlaa,paint-specular`, runs feature Clippy before the feature tests, builds the final executable with those features, and stages the pinned runtime and owner-prepared notice beside it. Android is unchanged. An ordinary subsequent build remains featureless; repeat the explicit configuration when making a DLAA release.

The private UTF-8 JSON contains `sdk_root`, `vulkan_root`, `libclang_directory`, `bindgen_extra_clang_args`, `license_text`, and `license_sha256`. Paths, including the JSON path itself, must be absolute Windows drive or UNC paths. SDK310.5.3, Vulkan headers and libclang are existing local toolchain inputs; no setup script is executed and no SDK is downloaded or committed. `bindgen_extra_clang_args` supplies the machine's Windows/MSVC include arguments (the verified setup above uses the target/MS extensions and explicit MSVC/UCRT/shared/UM/WinRT include directories). `license_text` points to the already prepared required notices, with their actual SHA-256. Test-fixture license files are not production configuration.

```powershell
# Plan only: no compilation, application launch or artifact copy.
powershell -NoProfile -ExecutionPolicy Bypass -File tools/update_prototype.ps1 -DesktopDlaaConfig C:/absolute/private/desktop-dlaa.json -DryRun
# Coordinator: inspect the existing release plan, then run without -DryRun.
powershell -NoProfile -ExecutionPolicy Bypass -File tools/release_playable.ps1 -DesktopDlaaConfig C:/absolute/private/desktop-dlaa.json -DryRun
```

The updater restores its process environment and records features/config/executable/runtime hashes in the existing build metadata. Runtime DLL310.5.3 must match SHA8707e53b26c68c606b98bf31c223485ff30d310a261b1a36d48b2eaabc1507ec; notice text must match the supplied hash. SDK/header contents remain trusted explicit toolchain inputs, not a verified repository snapshot. Parser-only `--aa dlaa --help` support is recorded separately from GPU acceptance. Portable DLAA requires the actual matching feature-build metadata, unchanged config and exact current DLL/notice inventory before copying; `-NoPrototype` cannot reuse stale native metadata. Featureless portable releases omit the optional `launchers/Play GRID DLAA.cmd` and remove only that exact stale portable launcher.

G327 verification: actual ordinary/native updater plans, full release DryRun in an isolated local-only Git fixture (positive and refusal),24 controlled pipeline/portable cases,8 path cases and12 real direct/nested SHA checks. No real release, APK build, SDK/runtime copying or new GPU run was performed. Existing release DryRun may fetch Git metadata as before. A failed earlier nested PowerShell check is retained: inherited PS7 module paths hid PS5's `Get-FileHash`; local streaming .NET SHA-256 now avoids that module dependency without changing global settings. Actual native rendering remains the separately recorded G325/G326 evidence.

## Current centred antenna evidence (G341, 30 October 2026)

The previous G310 motion/depth and HDR rectangles missed the antenna, so their
broad car-body motion pass could not diagnose this feature. A fresh, centred
1920x1080 native-DLAA run uses the delivered G340 executable eb5076621cbb and
unchanged enhanced settings, normal history and Motion shutter 1/32. Raw depth,
velocity and paired HDR share actual GPU frame 793 / tick 1652. Thirty PNG requests
also complete; PNG0000 has the same requested tick, but a frozen PNG-to-GPU
transaction is not established. Private evidence and input hashes are under
`local/graphics/antenna-current01/run01/receipt.json`.

The primary shaft is included in both audit rectangles. Independent selected-pixel
analysis finds 34 currently covered shaft samples whose motion agrees with rigid
body projection (p99 residual 0.0143 pixel). Eleven rows in the observed 45-row
shaft span have no near-car depth sample; this is sparse current raster coverage,
not a measured fraction of a known triangle footprint. Displaced trace rectangles
instead contain current background depth and motion. Local coordinates in this
runtime pose basis are Y0.9903..1.1971 for the shaft; the earlier supposition that
it lies above the broad helper's Y1.65 limit was incorrect.

A short trace about 19 pixels left of the shaft becomes stronger between before
and after EarlyPostProcess HDR: the selected local flank-relative linear dark
contrast changes from 0.00624 to 0.03198. Main-line contrast decreases. DLSS runs
inside this interval, while Motion runs later, so final Motion is not required
for this occurrence. This does not establish exclusive DLSS causality, duplicate
geometry, previous visibility correctness or a general fix. There is only one
frozen raw frame and no object-ID/history packet. Private independent reports:
`local/handoff/drafts/antenna-motion01/FINDINGS.md` and
`local/graphics/antenna-current01/independent-hdr-review01/FINDINGS.md`.

The next narrow diagnostic is previous/current coverage with a verified matrix
and pose join. Repeating old K/L, frame-time or exposure matrices is not justified
by this result. The existing name-specific velocity-only antenna experiment stays
a temporary diagnostic, not a general correction or a renderer default.

One preceding-frame run completes at actual frame792/tick1649. Its body transform
matches frame793's stored previous body exactly, but four float32 words in the
camera matrix's last column differ. The strict join therefore remains
INCONCLUSIVE, unchanged in `runtime02/temporal-join.json`; no automatic repeat or
relaxed acceptance is used. A separately labelled approximate offline comparison
may quantify the effect of the arithmetic difference, but cannot turn this into
an exact-view/history proof.

## General opaque conservative-MV experiment (G345, November 2026)

The new default-off bounded experiment reuses the stock opaque prepass phase,
its registered draw ID, material bindings, batching and geometry. A scoped
view/render-frame/thread token selects an independently derived conservative
motion-only pipeline; unknown draw/shader/attachment domains refuse the entire
view. Depth remains read-only. The registered RawAux quarter-clip shader has a
separately checked ABI; there is no car-part name whitelist or copied geometry.
This is a diagnostic candidate, not the normal renderer or a completed fix.

After feature Clippy, nine focused tests and release compilation, a fresh native
Off/On pair using EXE `34ae3c89` passes eleven strict input controls. Actual raw/HDR
frame 793 / tick 1652 has exact poses, matrices, pre-Early HDR, depth and probe inputs;
16,276 raw motion pixels change with positive replay/selector evidence. Those
counters prove selection, not actual GPU draw counts or performance.

The quality result is negative. Extra antenna traces remain: selected HDR trace
contrast improves only about 3.3%, with mixed primary-shaft and moving PNG changes.
The fixed foreground roof mask also fails its supplementary 0.05 pixel control at
one sample (0.05403 pixel). A broad retained body volume has 93 motion samples above
0.5 pixel on On versus zero on Off; the maximum is 1,377.34 pixels at (873, 672). These
outliers cannot be dismissed by an aggregate body-volume pass. The corresponding
rigid reconstructed point has positive previous/current clip W, but the actual
fragment's varyings and primitive were not captured. Numerical extrapolation,
wrong writer and other hypotheses are not established causes.

Private immutable evidence:
`local/graphics/opaque-conservative01/raw-aux-runtime01/`, with
`antenna-analysis01/` and `foreground-analysis01/` (including localization).
No default promotion, visual fix, FPS or all-device compatibility follows.

A single-transaction fragment diagnostic adds an RGBA32 target beside the
unchanged RG16 motion output to observe actual current/previous clip W, pipeline
token and an optional existing instance index. It preserves the original vertex
stage, motion formula and alpha/material decisions. Fourteen focused CPU tests
and feature Clippy pass on the revised source; GPU attribution remains pending.
The earlier attempt is retained as a failed capture, not substituted evidence.

That attempt exposed an independent diagnostic clock bug: Snapshot records its
frame in PostUpdate, while Bevy's Last increments FrameCount before render
extraction. Equating those two counters rejected the intended transaction. The
revised guard uses exact extracted source frame/tick/view for written/readback
identity, preserving the separate render-frame selector and exact ROI. No frame
increment, tolerance or camera check removal is used. Its regression executes the
actual FrameCountPlugin and rejects stale frame/view/tick/ROI stamps; this is CPU
clock-identity proof, not a successful GPU join or an antenna-quality improvement.

The fixed-clock capture subsequently completes successfully (EXE `074aa1d6`).
All eleven strict reference controls pass, including bitwise whole-ROI motion and
depth, exact pre-Early HDR, matrices and recorded driving/probe inputs. Metadata
records render frame794 separately from source frame793/tick1652. Offline parsing
joins the source and MRT packet and identifies the final pipeline writer.

At (873,672), actual current/previous clip W are0.236192/5.123018; the retained
visible-depth rigid reconstruction gives4.257018/4.256505. At (881,553), actual W
are4.930382/4.930031. Both writers use the known stock StandardMaterial pipeline;
GPU output-instance indices70/66 are not CPU input indices, objects or primitive
IDs. All these W values are finite and positive, so a near-zero previous-W or
behind-camera explanation is not supported at these two centres. Actual writer
geometry and interpolation remain open. Broad post-HDR differences are retained;
input correspondence is not visual parity or an antenna fix. Full evidence:
`local/graphics/opaque-conservative01/replay-fragment-runtime02/`.

## G371 exact consecutive diagnostic readiness (2026-11-04)

The optional `GRID_TEMPORAL_CONSECUTIVE=1` diagnostic requires matching raw/HDR
capture ticks, an explicit ROI centre and normal-history native DLAA. It retains
two actual consecutive source/render transactions, each with independent raw
inputs and before/after EarlyPostProcess HDR buffers. The latter bracket covers
the whole stage, not an exclusive DLSS callback receipt. Previous-view/body bits
must match the preceding captured state; requested ticks are never retimed.
Current raster clip bits retain Bevy ViewUniform Mat4-inverse arithmetic. A
separate `expected_history_clip` records that camera state in the actual native
PreviousViewData producer's Affine-inverse arithmetic. Only that declared history
representation is compared to the following frame's actual previous-view bits;
body bits remain exact. The five GPU matrices and raster domain are unchanged.

Actual main-world warmup readiness is sampled in Update, stamped with source
FrameCount and extracted. Missing, false or stale readiness rejects stage
admission before consuming any latch bit; PostUpdate cover removal cannot admit
the earlier Update. Each recorder requires its buffers before consuming a stage.
Readback checks each independent GPU header against its frozen metadata.

Combined-feature Clippy and eight CPU regressions pass (G371, including the actual
warmup lifecycle and existing source-frame/capture tests). GPU transport and the
antenna defect remain unverified by those tests. This diagnostic changes no
motion-vector producer, temporal resolve or normal rendering default.

The actual native PreUpdate publisher test observed twelve differing words between
raster/history representations for one nonidentity camera on x86. Exact native
history equality and one-word corruption refusal pass; this is a diagnostic
arithmetic-domain finding, not proof of an antenna motion-vector defect.

G371 pair02 records actual source/render frame793/794 then794/795, ticks1652/1654.
Two raw and four HDR payloads pass exact GPU headers, sampled warmup readiness,
source/render adjacency and actual previous-history/body joins. Raster/history
representations differ in13/2 words in those moving frames. Native preparation
is1920x1080 with depth/motion/normal history; exclusive native dispatch remains
unverified. The antenna appearance is not claimed fixed by capture correctness.

The bounded pair analysis selects36/35 thin depth-foreground candidates with
explicit local bounds, without a known mesh/primitive ID. Their rigid-motion
residual maxima are0.006907/0.011974px. Sparse raster coverage remains; selected
shaft RGB maxima are modest, while the ROI fireflies lie elsewhere. This does
not uniquely identify the visible trace's cause. Preserve paired input buffers
and treat the30 motion PNGs as separate visual context, not frozen HDR joins.

The pinned SDK310.5.3 guide restricts Bias Current Color support to deprecated
Preset F and discourages it for latest models (sections3.12/3.15). Bevy currently
hardcodes its optional bias input absent. No mask or forced preset downgrade is
admitted by this evidence; actual internal preset remains unobserved. G371's
final mandatory package gate passes683 tests/Clippy/build/render.


## Current effective CPU geometry at the temporal transaction (G374)

An additional explicitly requested observer copies the current player-instance
`Assets<Mesh>` positions/indices and actual propagated `GlobalTransform` during
`ExtractSchedule`, before `AssetExtractionSystems`. It never substitutes the
source rest mesh or reconstructs deformation from a guessed physics transform.
`GRID_TEMPORAL_CPU_GEOMETRY_PIXELS` selects up to32 unique ROI pixel centres and
requires the existing exact consecutive pair. With the variable absent, this
observer and its per-frame copying are not installed.

The copied geometry is retained immutably only with the matching raw capture's
source frame, tick and exact body bits. Readback uses the existing frozen
jittered inverse and validated raw header/depth. Compact summaries contain
entity, unqualified source draw name, mesh asset, transform bits, current shape
hash and all admitted CPU triangle intersections/depth residuals. Vertices and
indices stay in process memory; no mesh asset payload is exported.

This is deliberately a CPU candidate association. Material/culling/visibility,
skinning, upload epochs and actual GPU primitive identity are not proved.
Those flags remain false; a unique ray hit cannot upgrade them. Missing query
components are not proof of complete model coverage. Limits are512 draws,
200000 vertices,400000 triangles and16MiB per copied frame,32 pixels and32 hits
per pixel. Unsupported/missing data, overbudget inputs, wrong frame/tick/body,
invalid header and nonfinite geometry/metrics refuse rather than truncate or
retime the capture. At most current plus two frozen copies can coexist.

The prior static geometry-ray helper is factored with its arithmetic/order and
front/back/distance policy retained. CPU tests exercise actual mutated mesh data,
immutable ownership, real ExtractPlugin scheduling against an asset-stage
sentinel, frame-domain and wrong-snapshot refusal, and known triangle/depth
math. The scheduling fixture installs no RenderDevice and proves no GPU upload.

Initial combined-feature Clippy and14 selected CPU regressions pass. A subsequent
extreme-coordinate test initially rejected its ray before reaching the intended
distance-overflow guard; that failed test is retained. The corrected projective
fixture and final combined-feature Clippy plus14 selected CPU tests pass with
zero failures/ignored tests. A fresh actual GPU pair is documented below; these
CPU results alone claim no antenna correction. Private source/tests/receipts are under
local/graphics/antenna-effective-mesh01/; proposals/review are retained under
local/handoff/drafts/effective-mesh-observer138/,
effective-mesh-extract-regression140/ and effective-mesh-readonly-review141/.

The actual combined349a8cac feature artifact also completes one windowless
native-DLAA pair: source frames793/794, ticks1652/1654, render frames794/795,
1920x1080 with ROI704,348/512x384 and warm-up Done34. The existing exact
RAW/HDR/history/body checks and new CPU summaries pass. All148 shared CPU
meshes have unchanged shape hashes across this pair. The two selected shaft
rays intersect unqualified drawMPJRI, while selected gap232,152 has zero CPU
hits in both frames. Closest residuals are millimetres, not proof of exact
hardware rasterization or a unique GPU primitive. All candidate/GPU-unverified
flags remain honest; no temporal correction is introduced by this diagnostic.
Actual receipts: local/graphics/antenna-effective-mesh01/pair01/one-case/.


## Source-matched CPU triangle projection (G378)

`grid-render-triangle-candidate PRIVATE_REQUEST.txt` is a bounded, CPU-only
`grid-probes` binary. It reads the source through the shared PSSG/mesh/draw
readers, requires an exact package SHA-256, explicit bundle and unique exact
draw ID, then requires its canonical position/index hash to equal the frozen
CURRENT CPU mesh hash. It never substitutes an unverified source rest shape.
The canonical hash is u64-LE position/index counts, f32-LE position bits and
canonical u32-LE indices. No source vertices, normals or UVs are printed.

The private key=value request supplies `mesh`, `mesh_sha256`, `bundle`, `draw`,
`current_shape_sha256`, actual sixteen-word `world_bits` and
`inverse_jittered_bits`, viewport `size`, `triangles`, `pixels`, `source_frame`,
`source_tick`, `entity`, `raw_metadata_sha256` and `cpu_summary_sha256`.
Matrices are comma-separated decimal u32 bit words in captured column order;
pixels are full-viewport integer centres separated by semicolons. Source-frame,
tick and metadata hashes label provenance supplied by the caller; this binary
does not independently reopen and authenticate the capture metadata. The
retained request adapter performs that prior strict capture join.

Reads are bounded on opened handles (16 KiB request, 64 MiB source), with at
most32 unique triangles and32 unique pixels. Singular/nonfinite matrices,
invalid indices, behind-eye/crossing triangles, duplicate or overbudget requests
refuse. Projection uses authored f64 inversion of actual captured f32 inverse
words: it is not the original forward matrix's f32 arithmetic or hardware fill
rule. The output marks CPU candidate/GPU primitive unverified explicitly.
`--self-check` covers known nonidentity matrix/area math, shape/index sensitivity
and singular/nonfinite projection refusal.

Actual retained requests match source drawMPJRI/meshx0_RDS,21 positions and25
triangles, to both captured current shapes at frames793/794. All25 triangles
have subpixel minimum altitude (perpendicular to their longest edge): ranges
0.0709-0.7036 and0.0697-0.7029 pixels respectively. This is not a measurement of
the complete antenna silhouette width. Across all25 triangles, centre-hit counts
at the four selected pixels are2/2/0/0 in each frame. Near-edge f64 projection
and the earlier f32 ray can disagree, so neither is upgraded to GPU coverage.
No antenna correction, motion-vector change or rendering default is introduced.

Changed-binary Clippy/release build, analytic self-check, both real source
requests and six refusal cases pass; a separate full25-triangle pair also
passes. Actual evidence (including the initial Clippy failure and corrected
run): local/graphics/antenna-source-projection01/. No GPU/window run was needed;
the normal app executable remained unchanged. Publication gate is recorded in
G378 rather than inferred from the diagnostic self-check.


## Matched creation-hint experiment: no default change (G379)

A private, typed process-start experiment compared library-default, J and K
creation hints through a minimal owned dlss_wgpu4.0.0 seam. It used the existing
SDK310.5.3, one actual feature artifact32f315d6/EXEb5f94d354ded38d360f81a1a2e78b9c9e0fd0c3fe8f41a54fae054ae07c36066,
without updating Bevy/SDK or editing shared registry sources. The normal control
made no preset setter/getter call. J/K required explicit native DLAA and refused
mixed SR/RR contexts; each process froze its policy before SDK initialization.

All three real zero-window runs passed the strict two-RAW/four-HDR/header,
actual consecutive native-history/body, warm-up and current-CPU-geometry joins.
Source frames793/794, ticks1652/1654, camera matrices, physics, all current mesh
shape/world rows and thirty PNG request stamps matched across arms. There was
exactly one successful1920x1080 context receipt per process: default no setter
and no echo; J echoed10; K echoed11. These are parameter/creation receipts,
not proof of the active internal model or GPU dispatch. The existing SDK update
thread also means a runtime DLL hash alone cannot pin possible internal models.

Before-AA HDR RGB was bit-identical across all three arms for both frames.
After-AA J differed from default in549184/551301 RGB components (mean absolute
linear differences0.001995/0.001952); K differed slightly, means0.0000491/0.0000480.
These are difference measurements, not quality scores. Native-pixel crops and
motion context show stronger antenna trails under J; K looks close to default
and does not solve the reported trail. No default hint/model equivalence is
inferred from that resemblance. The motion PNGs remain separate visual context,
not an exact postMotion join to the frozen before/after-AA HDR transaction.

Therefore neither hint is promoted and the experimental bridge is not added to
main solely for this unsuccessful quality trial. Its final source patch, hashes,
local branch codex/grid-graphics-dlaa-hints/32f315d6 and all failed/passing build
receipts are retained privately for reproduction. Publishing that source later
would still require its dependency-changing FULL gate; that gate was not run
for the declined code. This documentation-only result uses the docs gate.

Actual evidence: local/graphics/dlaa-creation-hint01/{native01,native02,native03,
native04,matched01}/ and local/handoff/drafts/dlaa-creation-hint-negative159/.
Matched native-pixel frame00/frame29 PNGs and thirty-frame GIF were shown to the
owner from matched01/review/. Antenna/thin-coverage quality remains open.

## External display-resolution motion preparation (G387)

The private comparison keeps a matched native 1920x1080 scene, raw prepass
depth and motion, identical pre-Early HDR, camera, jitter and driving inputs.
The test view points NGX at a separate 1x Rg16Float image and clears
MVLowRes. That image copies the closest visible reverse-Z sample from a 3x3
neighborhood. A 128x96 GPU readback at source frame 793, tick 1652 matched
the same CPU reference across all 12,288 pairs. The retained control uses
the normal SDK input and MVLowRes flag.

The moving sequences still show antenna copies. Post-reconstruction contrast
for the old lane rises from 0.01506 to 0.01804. The actual shaft is stronger
as well. Scope is one joined GPU audit tile plus the 30-frame image comparison.
The external preparation stays in the private diagnostic. The standard DLAA
launch path continues with its current input policy. Private receipts are in
local/graphics/dlaa-display-motion01/ and G387.

### Background motion under view rotation (G389)

Bevy 0.19.1 reconstructs the background at depth zero. It reprojects that
direction into the current and previous camera, then subtracts homogeneous
clip XY before converting to UV. Previous W varies under rotation. The shared
prepass shader now divides each visible projection by its own W. It preserves
finite offscreen displacements and returns zero when a direction is behind a
view or has no representable projection. The existing camera history reset
continues to manage cuts and restart.

On the matched Donington frame 793 at tick 1652 the original shader deviates
from the projective oracle by 1.31079 pixels at p99. The replacement measured
0.01451 pixels p99. The count above 0.5 pixels fell from 17,187 to zero among
43,554 background samples. Positive-depth geometry vectors and the selected
pre-temporal HDR input matched byte-for-byte. Two 120-frame camera/lifecycle
runs matched five camera changes, restart and six history resets, with no
shader errors. This corrects the depth-zero branch. The existing antenna trail
diagnostic samples positive-depth road and remains a separate open item.

### Thin opaque geometry separated from DLAA history (G391)

Three source-matched Donington runs use native DLAA and the same fixed
history reset. Stock includes the authored Lacetti antenna. Overlay adds
current 4× coverage while the antenna still enters the native history.
Separation excludes that exact draw from the input colour, depth and motion
and composites its current coverage in linear HDR after EarlyPostProcess.

At frame 793, tick 1652, only 34 source pixels in the current shaft change
in the bounded input HDR and raw depth/motion packets. The measured old
lane contrast after EarlyPostProcess is 0.02411 for Stock, 0.02404 for
Overlay and 0.00050 for Separation. On the GPU, all three coverage tiles
are byte-identical and contain 77 shaft pixels with fractional alpha.
They account for 144 of the 4× samples in that tile. The corrected scratch
graphs run Bevy's normal instance preprocessing and restore visible
current shaft coverage in the last arm.

The fixture constrains the geometry, motion, camera, opacity and scene.
Ordinary rendering still requires efficient source-role selection, matched
depth/coverage for cutout surfaces, transparent occlusion and motion
integration. The experimental passes and captures are private. See G391.

## Ordinary DLAA coverage and remaining work (7 December 2026)

The [fixed DLSS Quality qualification](GRAPHICS_DLSS_QUALITY.md) covers the related mixed-resolution path and paired ordinary DLAA controls.

The Windows DLAA path uses authored opaque aerial meshes from the same
source-part data for player and opponent cars. Before NVIDIA reconstruction,
the renderer extracts eligible draws from the active view's colour and
depth/velocity phases. It restores those phase entries after the main pass.
An unjittered depth-tested 4× companion supplies the current coverage.
The composite after reconstruction preserves the actual coverage mask
and replays eligible transparency against that depth. Full smoke uses the
ordinary optical draw. Reduced smoke uses the same smoke shaders with depth
reduced from the companion. Admission verifies the active view, attachments,
dimensions, material bins and prepared pipelines. The ordinary draw remains
available when the companion cannot submit. A change in the admitted input
requests a DLAA history reset. Existing camera and restart resets continue
to apply.

The glazing pass samples opacity in authored UV space. It supplies motion
from the nearest transmitting pane where the pane itself dominates the
pixel and keeps the original scene depth. Other transparent surfaces retain
their established path. The background pass restores a bounded part of the
current background that becomes visible through foreground coverage. This
uses the native motion/depth convention and also leaves the main depth
unchanged. All three corrections are part of ordinary supported DLAA.
The evaluation here uses display resolution for both reconstruction input
and output.

### Verification

The qualified offline Cargo candidate was `e872483f` on `4fcc141d`,
with Rust 1.99.0, features `dlaa,paint-specular`, and the SDK 310.5.3 Windows
x64 runtime (SHA-256 `8707e53b26c68c606b98bf31c223485ff30d310a261b1a36d48b2eaabc1507ec`).
The executable SHA-256 was
`48e84f3202e3c456458f689e2f821b79810389ab0bb0ce37ebff4937bd5ade14`.
All six matched offscreen pairs used the ordinary renderer, identical
frame requests and positive native GPU dispatch timing. Qualifying cases
covered two Donington turns in 300 consecutive frames, Lacetti side
smoke (96), damaged BMW glass and smoke at Shibuya (72), Mazda at Le Mans
(30), the Detroit fence in smoke (35), and camera changes/restart (288).
Both camera arms recorded the same six view changes and one restart reset.
On the five selected antenna checkpoints, the current and earlier corrected
shaft crop differed by at most one RGB code at p99. The older corrected
shape removed both lateral copies. The missing-runtime Vulkan fallback with
Enhanced graphics matched forced SMAA byte-for-byte, with no native
dispatch. Timing from fixed-rate offscreen captures does not measure FPS
in the game window.

The same executable also passed the ordinary Vulkan window check at
1280×720. The real menu entered a Donington race, native DLAA was
prepared, the test recorded the first-turn interval, changing camera and
restarting both reset the DLAA history, and the application closed
normally. The prime evidence is
`visible-menu-20261206T232810625Z/result.json` in the candidate directory.

Private evidence lives in
`local/graphics/dlaa-ordinary-resume01/stock-thin-release-e872483f/`,
including `build.json`, `qualification/`, `remus/` and
`smaa-fallback/result.json`. The user accepted the displayed REMUS motion
pair and the appearance of the fence and smoke controls on 7 December.
The private controlled front/behind overlap fixtures are in
`stock-thin-release-c93d0343/AerialSmoke/` (Full) and
`stock-thin-release-4df1e8c0/reduced-smoke/` (Automatic Reduced), under
the same evidence root. The fixture particle is absent from production.

### Residuals and follow-up

- **Glass lettering and heater lines.** The current strokes are sharper and
  have more contrast than the linear-light 1080p SMAA reference reduced to
  720p. Across the two matched intervals (26 and 27 frames), the temporal
  difference at comparable contrast goes from 8.11 to 7.47 and from 5.06 to
  3.80 intensity codes at the reported p90. Without contrast matching, it
  goes from 8.87 to 16.37 and from 5.78 to 10.31. Three separate 4K samples
  of the earlier glazing-only build also showed improved contour alignment
  at matched contrast and larger absolute differences. These are measurements
  of different properties. The stronger strokes and less distinct heater
  lines are visible in magnified review. Neither metric alone is a verdict
  on motion quality.
- **Interactions between passes.** On the same late interval and executable,
  glazing alone gives temporal p90 6.34 absolute and 3.60 at matched
  contrast. Adding background recovery while holding thin coverage disabled
  gives 6.41 and 3.61. Keeping thin coverage and disabling background
  recovery gives 10.28 and 3.80. This localizes the larger contrast
  difference to the thin coverage route. The companion was continuously
  composed during the selected interval. The exact cause inside that route
  is still open. To investigate, compare the ordinary camera with the
  companion idle, then with phase extraction on and final composition
  bypassed for capture. Record the native colour, depth, motion and reset
  state before reconstruction, then compare the coverage alpha mask and
  final HDR against the glazing-only run. Determine whether the divergence
  starts before reconstruction or at composition before changing filters
  or material opacity. Recheck both lettering ends in motion along with
  foreground smoke and both antenna turns. Use the same input poses and
  report raw and contrast-matched results together. See
  `remus/isolation/result.json`.
- **Thin geometry outside the tested conditions.** One subpixel shaft can
  still vary in strength along its length. Five isolated 4K SMAA frames
  with identical player poses also show light and dark shaft sections, and
  parts of the fine structure are stronger at 4K. Those shots do not certify
  presentation interpolation. Further work should capture both 4K and
  normal output in motion with matched timing, then improve current sample
  coverage only if a discontinuity survives that comparison. Validate
  multiple cars, views, lengths and distances. The companion currently
  admits a single compatible perspective view and falls back when shadowed
  local lights or unsupported transmission prevent matching the optical
  pass. These cases may still show the original temporal behaviour.
- **Fences and smoke.** At Detroit tick 495 in the prototype series, bright
  points over the wire varied with the exact source coverage. The ordinary
  build's fence lives in its regular primary draw, so point counts from a
  separate HDR receiver cannot be applied to it. The user accepted the
  visible fence and smoke comparison. If a repeat shows sparkling, capture
  the current wire alpha, background before and after reconstruction, and
  the same local pixels over several frames around occlusion and reset.
  Keep the actual smoke depth ordering and avoid using wire thickness to
  hide a coverage error.
- **Measured cost.** The companion shades current eligible samples and
  generates scene depth at 4×. Record real presentation frame time and GPU
  timings with and without the route over the same longer interactive run,
  including active smoke and heavy scenery. Use quiet-machine timing.
  Preserve the checked depth and transparency behaviour when evaluating
  cheaper depth or a tighter draw region.
- **Camera transitions.** In the offscreen camera and restart run the
  biggest paired whole-frame delta is p99 24 codes at t216, concentrated
  on trackside and distant edges. The older corrected aerial build
  reproduces that peak and differs from the current corrected build by
  zero at p99 on five nearby checkpoints. The normal window successfully
  resets history on camera change and restart. If a repeat shows a visible
  flash, align actual render frames and log the companion admission and
  history resets around the peak. See
  `qualification/camera-restart/max-camera-frame-delta.png` and
  `qualification/frame-delta-summary.json`.
- **DLSS Super Resolution.** The current NVIDIA runtime, motion/depth
  preparation, history events and fallback are reusable. Native DLAA
  explicitly checks that render and output sizes agree. For a first
  upscaling mode, choose the runtime's recommended Quality input size.
  Keep independent input/output extents throughout the depth, motion,
  composition and display code. Audit jitter and vector units against
  render size and the coverage buffers against the stage at which they are
  applied. Check texture LOD bias, HUD output resolution, window resize,
  camera cuts, smoke, antennae, glazing, fences and fallback. Measure
  actual performance and compare captures before offering additional
  quality modes. See the [NVIDIA DLSS integration guide](https://github.com/NVIDIA-RTX/Streamline/blob/main/docs/ProgrammingGuideDLSS.md).
