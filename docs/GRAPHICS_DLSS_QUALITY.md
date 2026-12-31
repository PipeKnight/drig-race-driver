# Fixed DLSS Quality on the ordinary renderer

Initial source audit at cb6651c8. Bevy 0.19.1, wgpu/Naga 29.0.4, dlss_wgpu 4.0.0, NVIDIA DLSS SDK 310.5.3.

| Pass | Source and extent | Consequence for Quality |
| --- | --- | --- |
| Bevy DLSS and raster main passes | SDK optimal settings determine the input; `MainPassResolutionOverride` crops the main viewport. Color, depth and motion allocations are physical-target sized, with valid pre-reconstruction samples inside the input rectangle. Ngx consumes the supplied subrect, reversed depth, low-resolution motion and jitter. Output color fills the physical viewport. | Pass the internal and output extents separately. Report both plus the actual attachment sizes. Preserve existing jitter, exposure and motion scaling from Bevy. |
| Main camera and ground cover | Baseline DLAA uses HDR, single-sample color and depth/motion prepasses. Ground-cover material chooses alpha compatibility with the camera MSAA setting. | Share the single-sample admission rule with Quality. Resolve missing SDK/adapter support before `Startup` so fallback selects the SMAA attachments and compatible materials. |
| Type2 Swig | Runs after reconstruction. Scene sampling uses output-space pixels, while `extra` refers to the prepass motion image and its valid part is the input viewport. | Remap output pixel centers to the current motion viewport. Keep authored blur length and signed vector scaling in output coordinates. Type2 stationary/no-blur and equal-size sampling keep their previous policies. |
| Automatic smoke and ground-skid transaction | Stock world draws use the active viewport. The special smoke replay requires view, color and depth to agree with the physical size. Its reduced-resolution companion also sizes its lists by physical extent. Several optional skid replay paths have explicit equal-size admission. | The shared Automatic compositor tracks physical storage and active pixels separately for Full and Reduced. The reduced depth clamp and upsample stop at the edge of the usable viewport. Unsupported or unprepared layouts retain ordinary rendering. Strict diagnostics stay on their original contracts. |
| G444 thin geometry, near pane motion and background | The first Quality build restricted all three passes to DLAA. Thin geometry can use its own unjittered scene depth at output resolution. Pane motion belongs to the input rectangle inside output-sized textures. | Render eligible opaque aerials at output size and composite them after reconstruction. Supply the nearest pane's motion before reconstruction. Keep the background correction specific to DLAA. |
| Screen-space transmission | The main 3D transmission pass resolves the camera viewport with `MainPassResolutionOverride` for every draw range, including the path that copies the scene behind glass. The backing textures use physical-target storage. The early transmission sky delegate and encoded lamp/Day masks have their own extent checks. | Glass geometry and its backing read must use the active internal rectangle before reconstruction. Exercise both reduced Quality and equal-resolution DLAA, including trackside glass. |
| UI and secondary views | DLSS is inserted only on `ViewerCamera`. Menu rendering, UI composition, mirrors, probes and shadows are separate owners. | Keep output pixel density and verify HUD using an actual full-size capture. |

The existing SDK includes 4.5 presets M and L. NVIDIA recommends K in Quality and supports overriding to M or L for a controlled comparison. The first DRIG implementation uses the SDK's default profile for Quality and records the exact runtime. This does not identify the effective model reported by the driver. To compare M and K, record the effective preset in a verified runtime and hold the build, inputs and selected SDK constant. [NVIDIA SDK releases](https://github.com/NVIDIA/DLSS/releases) · [NVIDIA preset guidance](https://www.nvidia.com/en-eu/geforce/news/nvidia-app-dlss-4-5-dynamic-multi-frame-generation-available-now/)

NVIDIA describes DLSS 5 Neural Rendering as an additional in-engine appearance stage for RTX 50 Series. The Assetto Corsa community example routes CSP's real DLSS inputs through ReShade and a D3D12 bridge. It is an architecture reference. The current RTX 4070 runs SR qualification with the signed release. Native Neural Rendering requires hardware, public developer support for DRIG's graphics backend or a supported integration path, and independent visual/performance decisions. [NVIDIA research](https://research.nvidia.com/labs/adlr/DLSS5/) · [Assetto Corsa community implementation](https://github.com/MaximeRocher/dlss5-assetto-corsa)

## Mode and dependency

With the optional `dlaa` feature and the verified runtime beside the executable, `grid-app --menu --aa dlss-quality` requests fixed Super Resolution Quality for the main camera. The existing `--aa dlaa` path uses equal sizes. Missing SDK or adapter support selects SMAA before camera and material setup. A featureless package also accepts the Quality argument and selects SMAA. The underlying Bevy context and evaluation calls still report their own failures. Live device loss, dynamic resolution and resolution transitions outside the tested cases require separate qualification.

The first Windows/Vulkan build on RTX 4070 requested NGX MaxQuality and dispatched successfully, but 1920×1080 output used a 960×540 viewport. In dlss_wgpu 4.0.0, `render_resolution()` returned the minimum permitted input size even though context creation used NGX's optimal size. The backport exposes the optimal fixed size in that accessor and retains the original min/max query. It leaves the DLAA equal-size case intact. [Vendored dependency](../third_party/README.md#dlss_wgpu-400) · [Upstream changelog](https://github.com/bevyengine/dlss_wgpu/blob/main/CHANGELOG.md)

## Additional Super Resolution presets

DRIG supports four fixed Super Resolution presets. The SDK
chooses the optimal input extent for the requested output and preset.

| Preset | Command-line value for --aa |
| --- | --- |
| Quality | dlss-quality |
| Balanced | dlss-balanced |
| Performance | dlss-performance |
| Ultra Performance | dlss-ultra-performance |

All four presets use the same camera setup, reduced-viewport smoke, transparency and
Type2 paths and the same SMAA fallback. Only DLAA enables the 1:1 background correction.

### Antenna coverage

A roof antenna can move by several pixels per frame across the road. In the
first DLSS captures, earlier positions remained visible beside the current
one. The renderer had kept the antenna in the jittered input because its
separate coverage pass required equal input and output sizes.

DLAA and all four DLSS modes now use the same path for eligible opaque
`/Aerials` meshes. The main view still uses the SDK's input resolution.
A separate unjittered camera draws the scene depth and antenna at output
resolution with four samples per pixel. When that view is ready, the
renderer removes the antenna from the main draw and prepass and blends
the visible samples into the reconstructed image. The separate smoke
pass uses its own output-sized viewport. If the coverage pass is unavailable,
the main view keeps the geometry. A change of path resets temporal history.

### Moving glass lettering

The Lacetti's rear window carries the REMUS lettering and fine heater lines.
When DLSS used the motion of the scenery behind the glass, the edges of the
letters broke up in motion. The previous pane pass required a DLAA camera
and equal input and output sizes, so it skipped all four upscaling presets.

DLAA and DLSS now copy scene motion, find the nearest visible pane and write
its motion into the private copy using the same input viewport as the
jittered prepass. The backing textures still match the physical output.
The vectors are already normalized. Reconstruction reads the copy and the
original scene depth. Other passes keep the original motion. Cameras sharing
a pane still use the ordinary material when the alternate filter is unsafe.

In matched 1440p and 4K Quality captures, compare frames 4, 40, 52, 69, 83
and 90. The letters stay together as the car turns. All four DLSS modes
and DLAA reported pane motion and antenna composition at both resolutions.

### Preset checks

The additional presets dispatched in five same-tick motion fixtures on RTX 4070,
Vulkan driver 621.47 and SDK 310.5.3. On 1920×1080 output, Quality, Balanced,
Performance and Ultra Performance used 1280×720, 1114×626, 960×540 and 640×360,
respectively. All five native modes reported seven resets in the camera/restart
fixture. Each upscaling preset without the DLL produced the same Detroit final
PNG as explicit SMAA. The six modes ran with Enhanced, where SMAA is active.
The original Detroit and Shibuya references used Baseline, where the normal
raster path retains MSAA 4×. The Shibuya comparison uses steering -0.075 in all
arms so the BMW survives the full script with damage after recent physics changes.
The matched 1440p FPS comparison is recorded below.

The comparison uses SMAA, DLAA and Quality controls, the same native binary and DLL,
the same scripted inputs and the same output viewport. Run the four windowed fixtures
from the table below with two samples per mode in mirrored order. Keep VSync and frame
pacing off and capture only logs during FPS sampling. Report confirmed internal and
output sizes, FPS, repeat spread and window frame-time tails. Validate static and
moving captures at 1080p, 1440p and 4K. Require successful native dispatch,
matching frame clocks, no render errors, readable HUD and no conspicuous persistent
ghosting or transparency ordering errors in turns, smoke and camera cuts. Keep the
missing-runtime raster control for each preset. Record the actual window output
extent before attributing an FPS result to 4K.

### 4K motion comparison at Redgate

The [README clips](../README.md#dlaa-and-dlss-in-motion) use Enhanced graphics
with the pane motion fix (executable SHA256 prefix `57a23bf58ed2`). The Chevrolet Lacetti follows recorded
inputs on Donington route 0 in chase_close with one opponent. All 730 logged
player poses match across SMAA, DLAA and the four DLSS modes. Each run saved
111 frames at 3840×2160. The input sizes in descending order were 3840×2160
for DLAA, then 2560×1440, 2227×1253, 1920×1080 and 1280×720 for DLSS.
All five NVIDIA modes recorded GPU time in the Super Resolution pass,
successful antenna composition and pane motion.

The cinematic capture uses `GRID_CINE` with the game camera, a speed of 1 and
a window of ticks 465–695 at 30 fps. The loops show frames 45–88 at 15 fps.
The top crop starts at (1640, 774) and measures 418×472 pixels. The road crop
starts at (2570, 1570) and measures 418×180 pixels. The crops are at source
resolution before WebP encoding. Both loops use the same SMAA frames on the left.
Before the correction, frames 46, 59, 73 and 82 showed multiple antenna
positions in Quality. The new captures show a single antenna in each of
those frames across all four presets. The fixed capture clock provides no
information about real-time performance.

### RTX 4070 at 2560×1440

I measured this table on 31 December 2026 with `tools/aa_benchmark.py`. Its method, builds and commands are in
[GRAPHICS_AA_BENCHMARK.md](GRAPHICS_AA_BENCHMARK.md).

* Build: v0.1.5, `6e4989156` (executable SHA256 prefix `80ed3a1e3b55`, features `dlaa,paint-specular`).
* Machine: Intel Core i7-12700, GeForce RTX 4070 (12 GB), 32 GB RAM, Windows 11 Pro build 26320, NVIDIA
  driver 621.47, DLSS SDK 310.5.3.
* SMAA and DLAA rendered at 2560×1440, DLSS Quality at 1707×960.

| Scenario | SMAA<br>Static | SMAA<br>Original | DLAA<br>Static | DLAA<br>Original | DLSS Quality<br>Static | DLSS Quality<br>Original |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Donington Park, two turns | 156.11<br>(118.53 1% low) | 133.63<br>(102.34 1% low) | 145.94<br>(90.35 1% low) | 129.61<br>(95.85 1% low) | 155.30<br>(118.77 1% low) | 130.45<br>(96.30 1% low) |
| Detroit, fence and smoke | 127.65<br>(92.84 1% low) | 117.53<br>(82.99 1% low) | 141.09<br>(91.27 1% low) | 125.70<br>(86.58 1% low) | 153.20<br>(110.99 1% low) | 129.18<br>(98.05 1% low) |
| Shibuya, BMW and smoke | 121.07<br>(81.54 1% low) | 105.42<br>(82.04 1% low) | 132.13<br>(98.69 1% low) | 111.02<br>(75.58 1% low) | 135.32<br>(102.80 1% low) | 113.80<br>(84.26 1% low) |
| Shibuya, BMW and smoke (repeat) | 122.93<br>(87.42 1% low) | 103.60<br>(73.55 1% low) | 130.52<br>(87.08 1% low) | 111.59<br>(84.03 1% low) | 133.18<br>(94.62 1% low) | 111.89<br>(85.60 1% low) |

* 48 runs with 93,008 counted frames. In table order the tick ranges were 127–1754, 127–690, 130–877 and 128–877.
* The largest gap between the two passes was 2.65% for average FPS. For 1% low it was 42% at Donington Park with DLAA
  and Static (78 and 112 FPS) and 28% in the first Shibuya row with SMAA and Static (73 and 94 FPS). The other cells
  stayed below 16%.
* The tool threw away 14 runs because other programs used the processor, and repeated them.
* From Static to Original the average fell by 7.9% to 16.0%.
* Against the table of 25 December, same machine and driver: SMAA with Static is 9% to 28% faster, SMAA with Original
  10% at Donington Park and 27% in Detroit, and unchanged in Shibuya. DLAA and DLSS Quality stayed within 4.2%.
* The stalls of 30–70 ms in Detroit with SMAA and Original are gone ([F1866](../log/F1866.md)): the 1% low is 83 FPS
  instead of 23.

#### Earlier table of 25 December 2026

I measured this table on 25 December 2026 with `tools/aa_benchmark.py`. Its method, builds and commands are in
[GRAPHICS_AA_BENCHMARK.md](GRAPHICS_AA_BENCHMARK.md).

* Build: main `0c0a97c52` plus the benchmark tool, which does not change the game (executable SHA256 prefix
  `4053130277d2`, features `dlaa,paint-specular`).
* Machine: Intel Core i7-12700, GeForce RTX 4070 (12 GB), 32 GB RAM, Windows 11 Pro build 26320, NVIDIA
  driver 621.47, DLSS SDK 310.5.3.
* SMAA and DLAA rendered at 2560×1440, DLSS Quality at 1707×960.

| Scenario | SMAA<br>Static | SMAA<br>Original | DLAA<br>Static | DLAA<br>Original | DLSS Quality<br>Static | DLSS Quality<br>Original |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Donington Park, two turns | 131.93<br>(90.41 1% low) | 121.42<br>(85.13 1% low) | 141.50<br>(103.40 1% low) | 124.37<br>(85.97 1% low) | 159.27<br>(119.96 1% low) | 132.44<br>(101.91 1% low) |
| Detroit, fence and smoke | 99.60<br>(69.98 1% low) | 92.87<br>(23.24 1% low) | 145.54<br>(98.59 1% low) | 130.82<br>(91.68 1% low) | 157.54<br>(110.82 1% low) | 131.27<br>(90.04 1% low) |
| Shibuya, BMW and smoke | 111.42<br>(66.07 1% low) | 105.92<br>(73.11 1% low) | 132.80<br>(95.62 1% low) | 110.80<br>(80.24 1% low) | 133.48<br>(90.85 1% low) | 111.54<br>(82.10 1% low) |
| Shibuya, BMW and smoke (repeat) | 112.47<br>(74.89 1% low) | 104.67<br>(73.01 1% low) | 135.37<br>(100.39 1% low) | 110.66<br>(79.09 1% low) | 134.22<br>(92.94 1% low) | 111.44<br>(86.24 1% low) |

* 48 runs with 89,898 counted frames. In table order the tick ranges were 127–1755, 128–689, 128–878 and 128–878.
* The largest gap between the two passes was 2.93% for average FPS and 21.64% for 1% low, both in Detroit
  with SMAA and Original. The other cells stayed below 2.5% and 18%.
* The tool threw away eight runs because other programs used the processor. It measured two combinations again
  because their passes differed by more than 3%: DLSS Quality with Static at Donington Park and DLAA with
  Static in the first Shibuya row.
* From Static to Original the average fell by 4.9% to 18.3%.

**The low of Detroit with SMAA and Original.** Both passes have a few frames of 30–70 ms (five and nine) between
ticks 235 and 270. In the logged ones the render thread waits 42–62 ms in the driver's submit call.
I ran the combination four more times: two runs were clean (96.00 FPS, 62.05 1% low), two stalled again at
ticks 273–307 (93.96, 31.97). Two runs earlier that day were clean too.

I found the cause on 26 December ([F1866](../log/F1866.md)). The benchmark shows the FPS counter, and the way DRIG
measured GPU times for it made the driver hold some submits. With the counter hidden, its default on Windows,
22 runs had no such stall. The markers are now written another way, and 22 runs with the counter shown had none
either. This table still holds the figures of the older build.

The Shibuya rows cannot be compared with the older table below: the
[steering changed](GRAPHICS_AA_BENCHMARK.md#scene-changes).

#### Earlier table of 21 December 2026

On 21 December 2026 I tested release build `f8ccf2c31` (executable SHA256 prefix
`3f44e2d492ad`, features `dlaa,paint-specular`) on an Intel Core i7-12700 and
GeForce RTX 4070 with 32 GB of system RAM, Windows 11 Pro build 26320,
NVIDIA driver 621.47 and DLSS SDK 310.5.3. I used a 2560×1440 window,
Enhanced graphics and Vulkan with VSync, frame pacing, audio and frame capture off.

I set `--car-reflections static` or `--car-reflections original` explicitly
and checked the selected level in every log. Static captures the sky at load
time at 128×128 per face. Original uses a dynamic environment map at 256×256
per face. See [car reflections](CAR_REFLECTIONS.md#4-the-port-f670).
SMAA and DLAA rendered at 2560×1440. NGX reported 1707×960 for DLSS Quality.

| Scenario | SMAA<br>Static | SMAA<br>Original | DLAA<br>Static | DLAA<br>Original | DLSS Quality<br>Static | DLSS Quality<br>Original |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Donington Park, two turns | 96.62<br>(72.08 1% low) | 87.80<br>(69.18 1% low) | 85.35<br>(65.35 1% low) | 77.93<br>(54.46 1% low) | 88.84<br>(68.64 1% low) | 78.55<br>(61.65 1% low) |
| Detroit, fence and smoke | 79.79<br>(56.42 1% low) | 77.17<br>(44.61 1% low) | 120.87<br>(72.12 1% low) | 103.85<br>(77.96 1% low) | 126.05<br>(89.43 1% low) | 104.78<br>(75.97 1% low) |
| Shibuya, BMW and smoke | 86.16<br>(60.44 1% low) | 74.50<br>(49.12 1% low) | 87.06<br>(59.77 1% low) | 73.15<br>(52.37 1% low) | 87.08<br>(52.61 1% low) | 73.83<br>(51.90 1% low) |
| Shibuya, BMW and smoke (repeat) | 85.80<br>(62.02 1% low) | 73.78<br>(47.40 1% low) | 86.29<br>(59.17 1% low) | 72.74<br>(53.17 1% low) | 87.01<br>(61.51 1% low) | 73.35<br>(50.61 1% low) |

Each cell shows average FPS and 1% low. I ran the six combinations in column
order, then in reverse, for each row. All 12 runs per row ended with identical
car position, orientation and velocity. Both Shibuya rows use the same BMW,
smoke, camera and controls. The second explicitly requests
`--grade track --motion-shutter 0.05`. The first uses the defaults, which
also selected Type2 and 0.05. The last row is a repeat of the same workload.

I logged every `present_frame` interval with `GRID_PRESENT_TRACE=1`. I dropped
the first two one-second driving samples and excluded samples where the
window lost focus. I kept only ticks shared by all 12 runs per row and pooled
the matching frames from both runs in each cell. The 48 runs contributed
61,293 frames. In table order the tick ranges were 128–1758, 113–688, 129–880
and 113–864.

* Average FPS is 1,000 divided by the mean frame time in milliseconds.
* For 1% low, I applied the same formula to the slowest 1% of those frames,
  rounding the frame count up. These application intervals include tracing
  overhead and do not measure display latency.

The largest gap between repeats (higher value divided by lower value,
minus one) was 1.06% for average FPS and 29.27% for 1% low.
Small differences in the lows are inconclusive with two runs per cell.
The [previous benchmark](../log/F1579.md) used static reflections throughout.
The [Vulkan selection fix](../log/F1643.md) restored automatic dynamic
reflections on this GPU.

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
relative to equal-size DLAA. At the time of this test, only DLAA used the separate
thin-geometry path. Other GPUs and backends, manual resize/replay and direct model comparisons
such as K versus M remain open.

## Pre-upscale lighting and coverage checks

The render world can choose a smaller viewport after the application has
allocated its images and Bevy has prepared the light grid. A fragment's
position belongs to `main_pass_viewport`. Reconstruct camera rays and
select light tiles relative to that rectangle. For a texture read, map
back into the actual allocation, clamping filtered taps to active texel
centres. Post-upscale passes still use output coordinates.

- **Cockpit.** Draw opaque interior ownership and pack any MSAA samples
  at the same size as the jittered prepass. The image may be larger.
  Read the integer pixel directly; scaling a completed mask would change
  which side owns a silhouette. Missing draws still clear to unavailable.
- **Forward lighting.** `prepare_lights` runs in `CreateViews`, before
  DLSS sets the override in `PrepareViews`. The cluster grid covers the
  entire frustum. Use its XY dimensions with the final raster viewport
  in the shared lookup. The depth slices and the lists stay the same.
- **Deferred lighting and SSR** (experimental `--reflections deferred`
  and `--reflections ssr`). Reconstruct the receiver from the active
  camera ray, measure ray lengths in rendered pixels, and sample depth
  and reflected colour within the rendered part of each texture.
- **Roads and markings.** See [vehicle contact before upscaling](ROAD_MATERIAL_RESPONSE.md#contact-shadows-before-upscaling).

Window regression: Enhanced Vulkan, 1600×900, `--drive-ticks 900`,
`GRID_SERIES_SEED=3875819323`, `GRID_AUTOPILOT=1`, `GRID_PRESENT_TRACE=1`,
`GRID_TICK_INTERPOLATION=0`, `GRID_MAX_TICKS_PER_FRAME=1` and
`GRID_WINDOW_SHOT_TICKS=60,265,366,460,565,700,822`.
Use DLAA and SMAA controls and each DLSS preset. Check the prepared input
size in the log to distinguish a real dispatch from fallback. Match the
first presented camera pose at the selected tick for side-by-side review.

1. Donington route 0, Lacetti, one opponent. In `head-cam` look right
   (`GRID_FREE_LOOK=-1.48,0.0` with the original FOV, or `-1.1,0.0` at
   +40°). At ticks 366 and 460 watch the roof edge and the lower rear
   window as the fence goes by. Repeat with the Supra at +30°.
2. Haruna route 1, Supra, one opponent. Check the right barrier and
   rock face in chase at ticks 60 and 265, then at `-0.60,0.10`.
   The beam should fall off across the rock without rectangular cuts.
3. Donington chase, same reflection mode on both sides. At tick 265
   look for the moving shadow to the right of the car and the long
   shadow below the wall on the left. Compare against lit road nearby.

## Windowed performance on RTX 4070

Measured on Windows/Vulkan with the same `ed3146ccb2f7` native release and
signed SDK 310.5.3 used for the motion comparisons. The full integration gate
ran separately on `89be657afeb1`. Each scenario used two runs per mode in
DLAA, Quality, Quality, DLAA order at the same output size, with VSync and frame
pacing off and no frame recording. I discarded the first two driving samples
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
