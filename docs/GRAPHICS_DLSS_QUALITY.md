# Fixed DLSS Quality on the ordinary renderer

Initial source audit at cb6651c8. Bevy 0.19.1, wgpu/Naga 29.0.4, dlss_wgpu 4.0.0, NVIDIA DLSS SDK 310.5.3.

| Pass | Source and extent | Consequence for Quality |
| --- | --- | --- |
| Bevy DLSS and raster main passes | SDK optimal settings determine the input; `MainPassResolutionOverride` crops the main viewport. Color, depth and motion allocations are physical-target sized, with valid pre-reconstruction samples inside the input rectangle. Ngx consumes the supplied subrect, reversed depth, low-resolution motion and jitter. Output color fills the physical viewport. | Pass the internal and output extents separately. Report both plus the actual attachment sizes. Preserve existing jitter, exposure and motion scaling from Bevy. |
| Main camera and ground cover | Baseline DLAA uses HDR, single-sample color and depth/motion prepasses. Ground-cover material chooses alpha compatibility with the camera MSAA setting. | Share the single-sample admission rule with Quality. Resolve missing SDK/adapter support before `Startup` so fallback selects the SMAA attachments and compatible materials. |
| Type2 Swig | Runs after reconstruction. Scene sampling uses output-space pixels, while `extra` refers to the prepass motion image and its valid part is the input viewport. | Remap output pixel centers to the current motion viewport. Keep authored blur length and signed vector scaling in output coordinates. Type2 stationary/no-blur and equal-size sampling keep their previous policies. |
| Automatic smoke and ground-skid transaction | Stock world draws use the active viewport. The special smoke replay requires view, color and depth to agree with the physical size. Its reduced-resolution companion also sizes its lists by physical extent. Several optional skid replay paths have explicit equal-size admission. | The shared Automatic compositor tracks physical storage and active pixels separately for Full and Reduced. The reduced depth clamp and upsample stop at the edge of the usable viewport. Unsupported or unprepared layouts retain ordinary rendering. Strict diagnostics stay on their original contracts. |
| G444 thin geometry, near pane motion and background | The late compositors compare output-size coverage and sample IDs directly to depth, color and history pixels from the raster input. Their overrides, companion assets and material pipelines are admitted only under `DlaaView` and equal dimensions. | Quality uses ordinary geometry and the ordinary glazing path for these passes. The native corrections continue to require 1:1. Validate moving antenna, rear lettering, transparency and smoke on reduced input. Adapt a pass only when its input and output ownership can be re-established. |
| Screen-space transmission | The main 3D transmission pass resolves the camera viewport with `MainPassResolutionOverride` for every draw range, including the path that copies the scene behind glass. The backing textures use physical-target storage. The early transmission sky delegate and encoded lamp/Day masks have their own extent checks. | Glass geometry and its backing read must use the active internal rectangle before reconstruction. Exercise both reduced Quality and equal-resolution DLAA, including trackside glass. |
| UI and secondary views | DLSS is inserted only on `ViewerCamera`. Menu rendering, UI composition, mirrors, probes and shadows are separate owners. | Keep output pixel density and verify HUD using an actual full-size capture. |

The existing SDK includes 4.5 presets M and L. NVIDIA recommends K in Quality and supports overriding to M or L for a controlled comparison. The first DRIG implementation uses the SDK's default profile for Quality and records the exact runtime. This does not identify the effective model reported by the driver. To compare M and K, record the effective preset in a verified runtime and hold the build, inputs and selected SDK constant. [NVIDIA SDK releases](https://github.com/NVIDIA/DLSS/releases) · [NVIDIA preset guidance](https://www.nvidia.com/en-eu/geforce/news/nvidia-app-dlss-4-5-dynamic-multi-frame-generation-available-now/)

NVIDIA describes DLSS 5 Neural Rendering as an additional in-engine appearance stage for RTX 50 Series. The Assetto Corsa community example routes CSP's real DLSS inputs through ReShade and a D3D12 bridge. It is an architecture reference. The current RTX 4070 runs SR qualification with the signed release. Native Neural Rendering requires hardware, public developer support for our backend or a supported integration path, and independent visual/performance decisions. [NVIDIA research](https://research.nvidia.com/labs/adlr/DLSS5/) · [Assetto Corsa community implementation](https://github.com/MaximeRocher/dlss5-assetto-corsa)

## Mode and dependency

With the optional `dlaa` feature and the verified runtime beside the executable, `grid-app --menu --aa dlss-quality` requests fixed Super Resolution Quality for the main camera. The existing `--aa dlaa` path uses equal sizes. Missing SDK or adapter support selects SMAA before camera and material setup. A featureless package also accepts the Quality argument and selects SMAA. The underlying Bevy context and evaluation calls still report their own failures. Live device loss, dynamic resolution, additional quality modes and resolution transitions outside the tested cases require separate qualification.

The first Windows/Vulkan build on RTX 4070 requested NGX MaxQuality and dispatched successfully, but 1920×1080 output used a 960×540 viewport. In dlss_wgpu 4.0.0, `render_resolution()` returned the minimum permitted input size even though context creation used NGX's optimal size. The backport exposes the optimal fixed size in that accessor and retains the original min/max query. It leaves the DLAA equal-size case intact. [Vendored dependency](../third_party/README.md#dlss_wgpu-400) · [Upstream changelog](https://github.com/bevyengine/dlss_wgpu/blob/main/CHANGELOG.md)

## Initial diagnostic results

On build `ab3b428c7a64`, all four paired offscreen scenes completed with positive Super Resolution dispatch timings on both arms and matching capture clocks. Donington covered both turns with 300 pairs, Detroit fence smoke 35, Shibuya damaged BMW smoke 72, and the camera/restart sequence 288. The signed 310.5.3 DLL was identical for both modes. The separate missing-runtime control produced an identical final PNG to forced SMAA. The initial result still used the minimum viewport and ordinary rather than the Automatic smoke replay. Those images describe the diagnostic, not final Quality.

Private evidence is under `local/graphics/dlss-quality01/` in the delivery worktree. The accepted DLAA baseline is described in [Native DLAA](NATIVE_DLAA.md). The [advanced rendering roadmap](GRAPHICS_ADVANCED_RENDERING.md) separates Super Resolution, hybrid ray tracing, and path tracing.

## Verified fixed-resolution candidate

Release `ed3146ccb2f7` on `431ef74b`, Windows RTX 4070, Vulkan driver 621.47,
Rust 1.99.0, Bevy 0.19.1, wgpu/Naga 29.0.4. The signed SDK 310.5.3 runtime
hash starts with `8707e53b`. EXE SHA-256 `02cbf2b435b47c36cce80dd65400c29c967109b18350e3e48584dc7da5f4989c`.

| Fixture | Paired frames | Quality input → output |
| --- | ---: | --- |
| Donington, two turns | 300 | 1280×720 → 1920×1080 |
| Detroit, fence and tyre smoke | 35 | 853×480 → 1280×720 |
| Shibuya, damaged BMW and smoke | 72 | 853×533 → 1280×800 |
| Donington, camera changes and restart | 288 | 853×533 → 1280×800 |
| Shibuya, damaged BMW and smoke with Type2/Swig | 72 | 853×533 → 1280×800 |

Total **767** matched frame pairs. All five fixtures record nonzero native GPU
dispatch timings in each mode, Automatic smoke replay and matching capture
clocks. The camera/restart sequence records seven history resets in each mode.
The active Type2 fixture reports live vectors in each mode. The missing-runtime
Detroit run and explicit SMAA have identical final PNGs and matching 35-frame
clocks. The fixed clock selects matching frames for visual review. See the windowed benchmark below for real-time performance.

The first optimal-size release exposed a shared binding error in the 1:1 DLAA
optical companion when Reduced smoke was active. The verified build uses the
same viewport buffer for that companion after checking the matching extent.
The default-size DLAA controls in the table verify this overlap again.

The real Race Day window at 1280×720 entered driving, prepared 853×480 Quality,
recorded positive native GPU dispatch and completed 750 scripted ticks. The
window returned to the menu and exited after the one requested cycle. The
standard multi-cycle leak gate reports insufficient samples for this bounded
test. It is not a memory-soak result.

Use the full scene pairs and the native-pixel Donington vehicle crop in
`local/graphics/dlss-quality01/paired-final/`. The ordinary renderer with DLSS
Quality enabled can lose subtle tread, far-fence, and road texture details
relative to equal-size DLAA. The 1:1-only optical and current thin-geometry
paths remain scoped to DLAA. Other GPUs and
backends, 4K motion, manual resize/replay and direct model comparisons
such as K versus M remain open.

## Windowed performance on RTX 4070

Measured on Windows/Vulkan with the same `ed3146ccb2f7` native release and
signed SDK 310.5.3 used for the motion comparisons. The full integration gate
ran separately on `89be657afeb1`. Each scenario used two runs per mode in
DLAA, Quality, Quality, DLAA order at the same output size, with VSync and frame
pacing off and no frame recording. We discarded the first two driving samples
and retained focused windows. Frame counts and their real elapsed time determine
FPS. The 16 runs retained 22,290 frames and ended at matching scripted ticks and
poses within each scenario.

| Scenario | Output | Quality input | DLAA FPS | Quality FPS | Change |
| --- | ---: | ---: | ---: | ---: | ---: |
| Donington, Lacetti full turns | 1920×1080 | 1280×720 | 73.69 | 96.32 | +30.70% |
| Detroit, fence and tyre smoke | 1280×720 | 853×480 | 120.66 | 139.27 | +15.43% |
| Shibuya, damaged BMW and smoke | 1280×800 | 853×533 | 83.09 | 99.90 | +20.24% |
| Shibuya, damaged BMW, smoke and Type2/Swig | 1280×800 | 853×533 | 79.01 | 98.61 | +24.80% |

The largest spread between repeats of the same mode was 3.6%. The
camera-switch/restart fixture used the fixed capture clock to verify history
resets. A first windowed pilot lost focus. A second pilot had substantial
variation in its DLAA controls during other build activity. Both pilots are
excluded from the table. Raw timings, process snapshots and commands are private
under `local/graphics/dlss-quality01/fps-main01/window-abba-idle/`.
