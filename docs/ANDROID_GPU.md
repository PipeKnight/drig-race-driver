# Android GPU cost (P12, phone)

25 November 2026, Claude Code. Goal: 40+ FPS on the owner's phone (Xiaomi, Adreno 740,
2308 × 1080) without dips, through general fixes only and with no visible change to the
default look (owner, 2026-11-24). This page holds the phone measurements, the research on
tiled GPUs, and the Performance test rows that split the GPU cost. The CPU side and the earlier
phone work are in [PERFORMANCE.md](PERFORMANCE.md) ("Phone bisection", F555, F915, F925).

## 1. What the phone does now (APK 1a741c53, 2026-11-25)

The data comes from the owner's logs `log-20261125T143932Z-1a741c53e6dc.txt` (normal race) and
`log-20261125T144250Z-1a741c53e6dc.txt` (switches turned off one by one). Both are in the main
checkout under `local/android-logs/2026-11-25-xiaomi-b/` and are not in the repository. The
run was Donington, Lacetti, 11 AI. The table gives medians of the `frame_stats` lines. "both
single" means `main_single` + `render_single`.

| Run | FPS | avg ms | gpu ms | g_opaque ms | opaque draws |
|---|---:|---:|---:|---:|---:|
| normal | 24.3 | 41.2 | 38.0 | 29.2 | 59 |
| both single | 24.7 | 40.4 | 37.3 | 29.2 | 58 |
| shadows, foliage, ground, effects and HUD off | 27.4 | 36.5 | 33.4 | 27.1 | 58 |
| + only the cars (`empty_scene`), both single | 32.5 | 30.7 | 21.1 | 15.4 | 11 |
| pre-race menu (for comparison) | | | 8 | 0.55 | 232 |

Observed:

- **The render settings.**
  - The view is 1026 × 480: the dynamic height sits at its floor of 480 rows (F556), and the image is upscaled to the screen.
  - MSAA is 4x: `graphics_display … msaa=Some(Sample4)`.
  - HDR is off: Baseline preset, `hdr=false`, so the target is 8-bit, not Rgba16F.
  - One 3D view (`views3d=1.0`): no mirror camera in the chase view.
  - The car reflection cube is the static map, drawn once at load ([CAR_REFLECTIONS.md](CAR_REFLECTIONS.md)), so only the overlays cost per frame.
- **The display runs at 60 Hz.** `android_frame_rate requested_hz=60 result=0 display_hz=Some(60.000004)` and `android_frame_cap hz=Some(60.0)` (F636).
- **The GPU is the bottleneck.** The GPU time (38 ms) is nearly the whole frame (41 ms), and single-threaded execution changes nothing.
- **The opaque pass is most of the GPU time:** 29 ms in normal play, and 15–17 ms with only the cars drawn (11–16 draws).

Interpretation [I]:

- **Pacing.** At 60 Hz a frame lasts 2 or 3 vsyncs (33.3 or 50 ms). A GPU time of 38 ms therefore averages out near 41 ms, which is 24 FPS. A steady 40 FPS is not a 60 Hz divisor: it needs a 120 Hz mode presented every third vsync (section 5). 30 FPS needs the GPU under 33 ms with a margin.
- **MSAA stores cannot explain 29 ms.** Storing the 4x samples between the two passes moves about 1026 × 480 × 4 × (4 + 4) bytes ≈ 16 MB per store. With the load in the transparent pass, that is about 60 MB a frame, roughly 1 ms at the phone's bandwidth. Most of the opaque time is therefore fragment or vertex work, and the new rows (section 7) are there to split it.
- **The same phone ran faster a month ago.** F555 (2026-10-22, Nürburgring, 720 rows, MSAA 4x) measured 52–60 FPS while driving and 60 FPS with only the car drawn. Today Donington with only the cars drawn runs at 32 FPS on fewer pixels. The track and the scene differ, so this suggests a shader regression but does not prove one. The candidate commits since then are in section 8.

## 2. Bevy 0.19 render passes on a tiled GPU

Checked in the Bevy 0.19.1 and wgpu 29.0.4 sources (cargo registry):

- **The opaque and transparent phases are separate render passes.**
  - `main_opaque_pass_3d_node.rs:65` and `main_transparent_pass_3d_node.rs:82` both take the depth attachment with `StoreOp::Store`.
  - `texture_attachment.rs:40–80` always uses `StoreOp::Store` for colour, with `LoadOp::Clear` on the first pass and `LoadOp::Load` after it.
  - With MSAA, all multisampled colour and depth are written to memory after the opaque pass and read back for the transparent pass.
  - Bevy uses discard (`StoreOp::Discard`) only in its deferred, meshlet and cluster paths.
- **wgpu 29 can do better.** It has `LoadOp::DontCare` and `TextureUsages::TRANSIENT`. Changing the passes means patching Bevy's core pipeline, which is step 4 of the plan.

Sources (from the coordinator's research; the pages were not re-read for this entry):

- Qualcomm, Adreno best practices: use CLEAR or DONT_CARE loads, merge passes, and MSAA 2x is "practically free" on a tiler: <https://docs.qualcomm.com/bundle/publicresource/80-78185-2/topics/mobile_best_practices.md>
- Meta, never store all MSAA samples: <https://developers.meta.com/horizon/blog/loads-stores-passes-and-advanced-gpu-pipelines/>
- Arm's Mali best-practice guidance (no URL recorded): splitting a frame into passes can cost up to +400 % framebuffer bandwidth.

## 3. PBR shading on mobile GPUs

- An unlit material took an Adreno 618 from 11 to about 40 FPS: <https://github.com/bevyengine/bevy/issues/11213>. Direct light alone was about 30 % of the fragment time: <https://github.com/bevyengine/bevy/issues/10338>.
- Qualcomm (same page as above): fp16 / mediump arithmetic gives up to 2x.
- **Adreno LRZ.** LRZ is Adreno's low-resolution depth test. It turns off after any blended or colour-masked draw until the next depth clear, and also for draws that use discard or alpha-to-coverage. So alpha-tested foliage and the crowd should be drawn after the opaque geometry.
- Our own fragment shaders call `apply_pbr_lighting` without checking the `unlit` flag, as `track_surface.wgsl`, `paint_environment.wgsl` and `window_response.wgsl` do. So a material-level `unlit` switch would not cover them. The `lighting` row therefore removes the lights and environment maps instead, which every shader sees.

## 4. Pre-rotation

- `wgpu-hal-29.0.4/src/vulkan/swapchain/native.rs:202` always sets `pre_transform(IDENTITY)`. On a landscape phone, SurfaceFlinger then rotates every frame we present.
- Google measured 1–3 ms of extra work and a 40 % higher GPU clock for this: <https://developer.android.com/games/optimize/vulkan-prerotation>.
- **Fix (step 2).** This needs a wgpu-hal patch, since wgpu-core is already vendored under `third_party/`:
  - set `preTransform = currentTransform`;
  - give the swapchain the identity (portrait) size;
  - apply the rotation in our final upscale blit.

  It goes in behind a switch for an A/B run, and becomes the default only after a phone log shows a gain and no visible change.
- **Switch (F927).** `[diagnostics] pre_rotation = on` (or `GRID_PRE_ROTATION=1`), off by default; `tools/android_bench.ps1 -PreRotation` sets it. The log prints `render_pre_rotation on`. The patch is in `third_party/wgpu-hal`, `third_party/bevy_render` (surface size) and `third_party/bevy_core_pipeline` (rotated upscale blit and scissor); third_party/README.md lists the changed lines. Only the last pass, which writes the swapchain, rotates; the camera views, the dynamic resolution and the UI stay landscape.
- The rotation direction follows the Vulkan definition (`ROTATE_90`: the image content is rotated 90 degrees clockwise). If the phone shows the picture upside down or sideways with the switch on, the shader mapping in `blit.wgsl` is the place to check.

## 5. Frame pacing

- F636 asks for 60 Hz, and the phone grants it (section 1).
- **40 FPS** needs a 120 Hz display with every frame shown for exactly 3 vsyncs, which means a GPU time under 25 ms. That can be done with Swappy or with `ANativeWindow_setFrameRate` plus our own present pacing: <https://developer.android.com/games/sdk/frame-pacing>.
- **30 FPS** at 60 Hz is the fallback.
- Pacing is step 3, once the GPU time is near 25 ms. Pacing alone cannot make 38 ms fit.

## 6. Other findings

- **GPU preprocessing and indirect draws are on for the Adreno 740.**
  - Bevy blocks Adreno 730 and older, except the 720 (`gpu_preprocessing.rs:1328–1333`).
  - The adapter offers `MULTI_DRAW_INDIRECT_COUNT`. Reports on whether multi-draw-indirect-count is slow on Adreno disagree, so the `no_indirect` row measures it. Measured: 0.6 to 0.7 ms of GPU time less without them on the Adreno 740, so Adreno phones draw directly (row 912); the word `indirect` brings them back.
- BC textures are native on Adreno 7xx.
- **Skinned meshes take the uniform skin path on Adreno (row 158, 2026-11-27).**
  - Observed on the Adreno 740 (Vulkan driver of 06/04/23): with Bevy's storage-buffer skin path (`joint_matrices[current_skin_index + i]`, one storage buffer for all skins), no skinned mesh was drawn. The cockpit driver was missing (run A, owner: hands not visible), with no pipeline or validation error. With `GRID_BEVY_SKIN_UNIFORM=1` (the uniform path: one dynamic-offset uniform block per skin, no batching), the hands were on the wheel (run B2), at the same GPU time. Logs: `local/tyre-ab/phone-A`, `phone-B2`.
  - Interpretation: the driver mishandles the storage-indexed skinning; which part (the index read through the mesh-uniform buffer or the storage binding) is not known.
  - Fix: vendored `bevy_pbr` `skins_use_uniform_buffers` chooses the uniform path on every Adreno (`bevy_render::get_adreno_model` of the recorded adapter), the same model check Bevy uses for its own Adreno quirks. Only the 740 is tested; older and newer Adreno models are assumed to share the fault. `GRID_BEVY_SKIN_UNIFORM=0` or `=1` overrides; the log line `skin_path uniform=... adreno=...` shows the choice.
  - The tyre walls' damage slab (`tyrewall_black_a_damage`, six `Point_*` joints) is the other skinned mesh in a race. Missing, it fits row 149's report (the wall gone after a hit, top tyres hanging). The owner checks it on the next APK.
- **Thermal throttling.** Android's ADPF thermal headroom API reports it, and Google recommends runs of 15+ minutes. The owner's runs are minutes long, so the numbers here are early-run numbers.
- **Profiling without root.** Android Performance Analyzer or AGI (Android GPU Inspector) work on a debuggable APK, and the profile APK is debuggable.

## 7. Performance test rows for the GPU split (F-entry of 2026-11-25)

New test-only switches (`perf_test.rs`). Each one changes only the running view and nothing is saved:

The 2x MSAA row (`mobile:msaa2`, `Msaa::Sample2`) first panicked on the phone: the track's alpha-coverage
materials (`foundation_backing.rs` source coverage, used in every normal race) routed only 1x and 4x and called
`expect` on any other sample count ("source coverage refused unsupported pass", F927). Since F927 every multisampled
main pass (2x or 4x) takes the same hardware alpha-to-coverage variant, and an unknown variant keeps Bevy's stock
descriptor with one `source_coverage unsupported_variant` log line instead of a panic, so no MSAA setting can crash
the race.

| Row (screen) | Label | What it changes | What it isolates |
|---|---|---|---|
| Anti-aliasing 4x → Off | `mobile:msaa2` | 3D camera `Msaa::Sample2` | MSAA 4x vs 2x on a tiler |
| Anti-aliasing → Off | `mobile:msaa_off` (existed) | `Msaa::Off`; wins over `msaa2` | all MSAA cost |
| GPU-built draws → Off | `mobile:no_indirect` | `NoIndirectDrawing` on the 3D camera (the default on Adreno phones, row 912) | GPU preprocessing / multi-draw-indirect cost |
| Car reflections → Off | `off:reflections` | the cars' reflection overlays hidden; the dynamic cube (if a dynamic level is set) draws no faces | the overlay draws |
| Lighting → Off | `off:lighting` | every directional, point and spot light hidden; the 3D camera's `EnvironmentMapLight` and `GeneratedEnvironmentMapLight` removed (restored on Off) | the light loops, shadow lookups and cube samples of every PBR fragment, including our own shaders |

Words without a screen row (`GRID_PERF_TEST`, `[diagnostics] perf_test`, `android_bench.ps1 -PerfTest`):

| Word | Label | What it changes |
|---|---|---|
| `hard_shadows` | `mobile:hard_shadows` | 3D cameras filter shadows with one hardware 2x2 compare (`ShadowFilteringMethod::Hardware2x2`) |
| `tiny_shadows` | `mobile:tiny_shadows` | sun shadow map 256 px, cascades 4/25 m (`light_shadows` is 1024 px, 6/60 m) |
| `local_lights` | `off:local_lights` | point and spot lights hidden; the sun and sky light stay |
| `env_maps` | `off:env_maps` | the 3D camera's environment maps removed (the `lighting` part without hiding lights) |
| `lean` | all of: `msaa_off`, `light_shadows`, `small_casters`, `far_props`, `reflections`, `hard_shadows`, `local_lights`, `tiny_shadows` | the ceiling of the mobile cuts; adds to the other words in any order |
| `no_reflections` | `reflections` + `env_maps` | every reflection path off |

`GRID_HIDE_MATERIALS=crowd,mapped` (a build with dev-tools; on the phone an `env` line in `bench-args.txt`) hides every mesh with one of the named materials,
for finding the draw that costs time or hangs the GPU: `crowd`, `mapped` (ornaments), `raw`, `front`, `track`, `decal`, `cards` (trees), `smoke`, `skids`, `cloth`, `standard`, `skinned`, `props`, `all`. Parts of the raw scenery's shader (row 903): `raw_safe`, `raw_flat`, `raw_solid`, `raw_half`, `raw_mark`, `raw_no_sun_map`, `raw_no_gloss`, `raw_no_standard` (`hide_materials.rs`).
`GRID_SLOW_TICKS=1600:1660:30` draws ticks 1600 to 1659 in slow motion, 30 pictures a tick (`slow_stretch.rs`); more stretches after `;`. The race with fixed inputs shows the same picture at the same tick, and the rare freezes of row 903 come at certain pictures, so this forces them. `GRID_TREE_SHADER=twice` brings back the lighting that ran below the trees' night formula and was then replaced; `no_pow` freezes the Adreno 740 more often and serves as the control. The see-through scenery's shader is built without the engine's lighting wherever the track's own light formula has full weight all race, and without the loop over scene decals, which no scene has (row 903); `GRID_RAW_SHADER=twice,decals` brings both back, each word alone one of them. Placed ornaments follow the same rule, and on routes with a clock they change with the timeline (row 985); there `GRID_ORNAMENT_SHADER=twice,decals` brings both back.
Lists parted by `;` take turns every `GRID_HIDE_SECONDS` (15), so `;crowd;;mapped` compares them within one drive, from the same place; the log says `hide_materials turn=`. Since 28 December 2026 it also reaches merged track parts and ornaments; before, those came back every frame.

Not added:

- **HDR off:** the phone already renders without HDR (section 1).
- **A separate mirror camera row:** the existing `mirror` switch covers the only mirror, the head-cam one, and the chase view has none.

### Auto cycle

`[diagnostics] perf_test = auto` (any build with dev-tools, including the phone APK) or `GRID_PERF_TEST=auto` (desktop)
runs 16 steps of 20 s, 5 min 20 s in all (owner, 2026-11-25: one pick, about 20 s a step, normal at both ends, under
6 minutes, only rows that can change GPU time):

1. normal;
2. each part alone: shadows, foliage, ground cover, effects, HUD;
3. all six parts off, then only the cars;
4. 720 rows;
5. MSAA off, `msaa2`, `no_indirect`, `reflections`, `lighting`;
6. only the cars without lighting;
7. normal again: the change against step 1 is the heat drift.

The cycle waits for the first race tick and holds while the race is paused, so loading and the menu do not eat steps.
Samples, the mirror and the two executor rows stay screen-only (no GPU change, or F925: no gain). The phone has no Auto
row (F559); the bench below sets the setting instead. Every `frame_stats` line carries `perf_test=<label>`, and
`py -I tools/phone_profile_summary.py --table LOG` prints one row per step (medians of FPS, frame time, GPU passes and
draws, p10 FPS, the change against the first normal step) and the drift line.

**Camera views** (owner, 2026-11-25: press every 30 s, in turn, Change View and Look Back; this also keeps the screen
awake). `tools/android_bench.ps1` does it from the PC: every `-PressSeconds` (30) it reads `dumpsys window` and, only
when `org.reassembly.grid` has the focus, holds the race's on-screen VIEW zone for 150 ms or the LOOK zone for
`-LookSeconds` (5) with `adb shell input swipe` on one point (`touch_controls.rs` zones; a plain tap ends inside one
frame and the game would miss it). Without the focus it sends nothing. Each press, sent or skipped, goes to
`presses.txt` with its seconds since `am start` (the game log's clock starts within about 0.1 s of it).
`phone_profile_summary.py --table --presses presses.txt` labels each 1 s window with its camera: the view of the
game's last `drive_camera event=change view=` line, or `back` inside a Look Back hold. It then adds the medians per step
and camera and an all-steps line per camera (FPS, frame ms, GPU ms, `g_opaque`, opaque draws), dropping the window of
each change. The presses run on their own 30 s clock, so the steps see different cameras; compare a step's cameras
with the all-steps lines, not steps with each other. (An in-game timed camera schedule was tried first and dropped
for this.)

### USB bench with no touch (`tools/android_bench.ps1`)

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File tools\android_bench.ps1
```

1. Checks for exactly one authorised phone.
2. `adb install -r` of the newest profile APK (keeps the app's data folder).
3. Pushes `bench.ini` and `bench-args.txt` into the app's files folder. `bench.ini` holds the owner's usual race
   (Donington, Lacetti, 11 AI, Normal, as the event menu writes it), `force_feedback = off` (owner, 2026-11-25: no
   vibration, the phone lies on a table), `autopilot = on`, `perf_test = auto` and `[video] render_height = 480`
   (`-RenderHeight`, '' keeps the phone's own). Fixed rows make the steps comparable: in the first bench the dynamic
   rows moved between 1180x552 and 1026x480 from step to step, and the GPU time follows the pixel count.
4. Waits until the battery is at or below 40 °C (`dumpsys battery`, at most 15 min), then `am force-stop`, `am start`
   of `LauncherActivity`, waits 450 s, `am force-stop`. The temperature before and after goes into `run.txt`.
5. Removes its two files, pulls the new `Download/GRID-Reassembly` log into `local/android-bench/<time>/`, saves the
   game's logcat lines and prints the table and a verdict. The verdict fails when the log lacks the `android_bench`
   line or `drive_force_feedback off`.

The game reads `bench-args.txt` once at start and deletes it (`event_menu::android_args`, dev-tools builds only); its
lines are the arguments `--settings …/bench.ini --drive-ticks 30000`. A scripted drive with `autopilot = on` skips the
Race Options screen and drives itself (`drive_autopilot enabled=true scope=scripted-validation`). The owner's settings.ini
keeps its other keys (controls, video); bench.ini is read last and wins only on the keys it sets.

The phone has no shell environment. `-SetEnv NAME=VALUE` (repeatable) writes `env NAME=VALUE` lines into
`bench-args.txt`, and the game sets the `GRID_`-prefixed ones as environment variables before the app is built
(`event_menu::bench_split`). An example is `-SetEnv GRID_PERF_TIMING=1` for the per-stage physics lines
(`perf_timing`, `perf_rebounded`); the start line `android_bench args=[…] env=[…]` shows them. Any other `env` line
stays an ordinary argument. `-PerfTest none` writes no `perf_test` key, so the run uses the app's own default (lean
on the phone since F928).

`-Ini 'graphics.motion_blur=off;video.look=baseline'` adds settings keys to `bench.ini`, and `-GameArgs '--graphics enhanced'` adds game
arguments. While the race runs the bench samples `scaling_max_freq` of each CPU policy and the thermal status into `limits.txt`. Its
`cpu_limits:` line gives the lowest limits and says `changed=…` when one moved, so that run should not be compared with the others. The
`spread:` line gives p95, p99 and the slowest 100 frames in a row.

Exit codes: 0 pass; 1 no log; 2 set-up fault; 3 too warm at the start; 4 stopped at the temperature limit; 5 presses without the
window focus; 6 the game quit or never raced, with the first error from the log.

Thermal soaks: `-Sustained` writes `[diagnostics] sustained_performance = on`. At start-up the app then calls
`Window.setSustainedPerformanceMode(true)` and, on Android 13+, `GameManager.setGameState` with gameplay
(`MainActivity.sustainedPerformance`); the log line `android_sustained_performance on supported=… game_mode=…
game_state=…` records `PowerManager.isSustainedPerformanceModeSupported()` and the game mode the user or system chose
(0 unsupported, 1 standard, 2 performance, 3 battery, 4 custom). An app cannot set its own game mode. The verdict fails
when the line is missing.

Display mode: `-SetEnv GRID_DISPLAY_MODE_HZ=<n>` makes the app ask for the supported mode (same panel size) with the
refresh rate closest to n through its own window's `preferredDisplayModeId` (`MainActivity.preferDisplayMode`); the log
line `android_display_mode requested_hz=… mode_id=… hz=… current_id=… supported=…` records the choice, and
`android_display_hz` the rate the system actually gave. Only our window attribute is set; no system setting.

The script uses only `adb install -r`, `push`, `pull`, `shell am start` / `force-stop`, `logcat` and `rm` of its own two
files. It never uninstalls, never changes a phone setting and never touches the rest of the data folder, which holds the
owner's GRID copy and settings.ini.

What the owner does on the phone: turn on USB debugging (Developer options), connect the cable, accept this PC's
"Allow USB debugging" prompt (with "Always allow"), keep the phone unlocked and on mains or charged, and leave it
lying flat with the screen on. The game keeps the screen on by itself.

### Owner run by hand (no USB)

1. Install the profile APK, start the Donington event and drive. Normal look, at least 30 s.
2. Pause → Race Options → **Performance test**. Turn one row Off, resume and drive about 20 s. Turn it back On before the next row. Do this for each row in turn: **Anti-aliasing 4x**, **Anti-aliasing**, **GPU-built draws**, **Car reflections**, **Lighting**.
3. Finally turn **Lighting** and **Whole scene** both Off, and drive 20 s.
4. Send the log. The whole run takes 3–4 minutes.

The pairs of rows to compare:

| Compare | Shows |
|---|---|
| Anti-aliasing 4x vs normal | MSAA 4x vs 2x |
| Anti-aliasing vs normal | all MSAA |
| GPU-built draws vs normal | indirect drawing |
| Car reflections vs normal | the reflection overlays |
| Lighting vs normal | shading |
| Lighting + Whole scene vs F925's `empty_scene` | shading in the car shaders |

### Phone results (2026-11-25, F927)

Phone without its case, 1026x480 (`-RenderHeight 480`), Baseline preset (no HDR, static car cube, no sky IBL), the
owner's race (Donington, Lacetti, 11 AI), camera presses every 30 s, medians of 250 s of race:

| Run | Battery °C | FPS | GPU ms | g_opaque | g_transp | opaque draws |
|---|---|---|---|---|---|---|
| normal | 37.8→41.3 | 23.2 | 35.6 | 27.7 | 3.4 | 70 |
| `off:reflections` | 37.8→41.4 | 23.4 | 34.4 | 28.0 | 1.7 | 70 |
| `mobile:no_indirect` | 39.6→41.8 | 23.5 | 34.1 | 26.5 | 3.1 | 524 |
| `lean` | 37.0→40.6 | 28.3 | 25.1 | 21.0 | 1.1 | 72 |

GPU ms per camera:

| Camera | normal | reflections off | no_indirect | lean |
|---|---|---|---|---|
| chase_close | 38.3 | 36.0 | 36.7 | 28.6 |
| chase_far | 37.8 | 36.0 | 35.1 | 23.6 |
| back | 37.1 | 35.2 | 35.5 | 26.4 |
| bumper | 31.6 | 31.0 | 30.9 | 24.0 |
| bonnet | 33.7 | 32.2 | 32.2 | 24.2 |
| head-cam | 42.6 | 42.0 | 42.0 | 34.7 |

- **Reflections** cost about 1.3–2.3 ms on the phone: the overlays' second, transparent draw. The phone draws no cube
  faces per frame.
- **GPU-built draws** cost nothing measurable on the GPU: 7x the draws, same GPU ms.
- **`lean`** removes about 10 ms (30 %), but still leaves about 21 ms in the opaque pass. Above 16.7 ms a 60 Hz frame
  lands on 2 vsyncs at best.
- **The rest** is shading of the opaque pass plus a fixed part. With nearly nothing drawn, the Auto cycle still showed
  about 22 ms: all parts off 23.5 ms, only the cars (11 draws) 21–27 ms. The next tool for it is a GPU frame capture.
- The Auto cycle's steps differ in camera and track position as well. Compare matched runs of a whole lap, as above,
  or the per-camera lines.

### AGI frame capture (tried 2026-11-25, failed)

AGI 3.3.3 (`gapit`) can trace the debuggable profile APK. What the attempts taught:

- gapis finds adb only through `ANDROID_HOME` or `PATH`.
- Under Git Bash, `MSYS_NO_PATHCONV=1` keeps the `/sdcard/...` paths intact.
- `-uri` is a regex on `action:package/full.Activity`. Use `org.reassembly.grid/org.reassembly.grid.LauncherActivity`.
- `gapit trace` sets the four `gpu_debug_*` global settings itself and removes them when it exits. It installs the
  helper `com.google.android.gapid.arm64v8a`, which has to be uninstalled afterwards.
- With `-start-at-frame`, the trace layer (GraphicsSpy) loaded in our process, and gapii waited for its connection.
  Meanwhile our main thread blocked for 5.8 s in `GameActivity.onSurfaceCreatedNative`, and gapis gave up as
  "Traced application is unresponsive". Try `-start-defer` next, or let the connection come before surface creation.

## 8. Candidate shader changes since F555 (2026-10-22)

From `git log --since=2026-10-22 -- '*.wgsl'`. Bisect them once the rows show whether the time is in lighting or in the rest:

- car reflection overlay and dynamic cube (F670–F688, F865);
- F813 world cube;
- F775 night and headlight terms;
- `track_surface.wgsl` (8 commits);
- F815 car sun terms;
- F705 water and light shafts.

## 9. Plan

The working plan, with its measured runs and order of steps, is [ANDROID_PLAN.md](ANDROID_PLAN.md). The November plan that stood here is
done or dropped: the per-part test rows exist (section 7), pre-rotation and 120 Hz pacing brought nothing (sections 4 and 10, row 153),
and the store and load work is row 498.

## 10. Toward 20 ms GPU: switch candidates (2026-11-26)

Goal (coordinator, 2026-11-26): the phone's GPU frame from about 25 ms toward 20 ms with no spikes, for a steady 30 FPS
with headroom and ideally 40+. Starting point, lean default (F928) on the phone, 1026x480, 60 Hz, the phone session's
run `f928-lean`: 38.1 FPS, GPU 21.47 ms; marker segments g_opaque 17.69, g_shadow 1.10, g_transp 0.97, g_ui 0.69,
g_upscale 0.29, g_post 0.08 ms. The head-cam is the outlier: 28 FPS, 29.2 GPU ms, 116 opaque draws (cockpit and mirror).

Throttling (phone session's 15-minute soak, lean, cap 60; coordinator 2026-11-26): after about 2 minutes FPS falls
from 32 to about 25 and GPU ms rises from 23 to 27–30 (chase_close 27.4, head-cam 35.0). The real target is the warm
phone: its GPU frame must fit 33 ms, which needs about 25 % headroom over the cool numbers. Energy per frame counts as
well: fewer bytes and fewer ALU operations mean less heat. Every winner gets a warm repeat besides the cool pair.
[I] This ranks the size cull and the fragment cuts (`tonemap`, rows) above `adpf`: hints may raise the clock and the
heat, so `adpf` wins only if a warm run shows it.

[I] The opaque pass is about 82 % of the GPU frame and hardly moves with content (section 7: all parts off still
23.5 ms; the cars alone 15.4 ms of opaque from 11 draws). Two explanations fit: a fixed per-pixel cost of the PBR
fragment, or a GPU clock that the governor holds low under the vsync-paced load. Batch 1 separates them.

Every candidate is a runtime switch (`perf_test` word, `android_bench.ps1 -PerfTest '<words>'`), off by default; on
the mobile preset the words add to `lean`. A switch becomes an Android default only after a phone gain beyond
run-to-run noise. The desktop default draws the same pixels (offscreen `shot.ps1` check, race and derby ticks 600/1500).

### Batch 1

- **GPU clock sampler** (`tools/android_bench.ps1`, every run, no switch). The phone's own shell reads
  `/sys/class/kgsl/kgsl-3d0/{gpuclk, gpu_busy_percentage, thermal_pwrlevel, devfreq/cur_freq, temp}` once a second
  into `gpu-clock.txt`; the run prints `gpu_clock: mhz_p10/median/p90, busy_mean, thermal_pwrlevel_max, governor,
  max_mhz`. Read-only; a file the shell may not read prints empty and the run goes on. Adreno 740 tops out near
  680–720 MHz; a median well under that with busy below 90 % means the clock, not the work, sets the 21 ms.
- **`adpf`** (`crates/grid-app/src/adpf.rs`): an Android performance hint session (API 33,
  `APerformanceHint_createSession`) for the main, render and pool threads with a 16.67 ms target; every frame reports
  the frame interval, and from API 35 (`reportActualWorkDuration2`) also the main thread's work and the newest GPU span
  from `frame_split`. Symbols are looked up with `dlsym`, so an older phone logs `adpf ... result=unsupported`. Only
  hints change, nothing is drawn differently. Expected: if the clock is low, a higher GPU clock and lower GPU ms in the
  same frames; if not, no change.
- **`tonemap`** (`perf_test.rs`): the 3D cameras draw with `Tonemapping::None` and `DebandDither::Disabled`. Without
  HDR (the Baseline preset) Bevy tonemaps inside every PBR fragment (TonyMcMapface: a 3D LUT sample) and adds the
  deband noise. The picture gets brighter highlights and loses the filmic curve, so this is a cost probe first; a
  cheaper curve would follow only if it wins. Expected: 0.5–2 ms of g_opaque if the fragment is the limit.
- **`cullNNN`** (`perf_test.rs`, `mobile::static_range`): every static mesh (not car parts: `MovingPart` never gets a
  range) is drawn only within NNN times its bounding radius, never nearer than 40 m, measured from its box centre,
  with a 10 % fade. Where `far_props` is nearer for a small prop, it wins. On 480 rows with a 60° view a mesh's
  diameter is about 830 · radius / distance pixels, so `cull200` hides meshes under about 4 px, `cull100` under 8 px
  and `cull60` under 14 px. The phone session's slow seconds (coordinator, 2026-11-26) are heavy views, not spikes:
  GPU 34 vs 23 ms, 2600 vs 1800 visible entities, 96 vs 62 draws. This caps that visible set by what the screen can
  show, for every track. Expected: fewer visible entities and draws in the heavy views, a lower p99 and fewer
  ≥50 ms frames; the average moves less.
- Existing words measured against plain lean, no new code: `lighting` (no sun or lights: the upper bound of shading
  cost), `env_maps` (no cube samples), `mirror` (no cockpit mirror pass: the head-cam row), `render360` (fewer rows:
  the per-pixel share), and `-PreRotation` (F927 measured it only under `normal`).
- `shadows` (existing word): no sun shadow pass at all. Lean already draws the cheapest shadows (`tiny_shadows`: a
  256 map, cascades within 25 m), so this is the ceiling of what shadow work is left in the heavy views.

### Batch 2: texture mip skip

The phone uploads every texture at full size: native BC (`texture upload ... path=bc` on the Adreno 740), the whole
mip chain, no level dropped (owner's question via the coordinator, 2026-11-26).

- **`mipskipN`, `mipskipN_M`** (`texture_upload::MipSkip`): at upload, every world texture loses its top N mip levels
  (N = 1–3). With `_M`, only textures whose larger side is at least M texels lose them. One level leaves a quarter of
  the base texels, two a sixteenth. Aspect and UVs stay, so only near detail goes: a surface the camera sees at less
  than one texel per pixel already samples those smaller levels.
- Rules combine, in one word joined by `+` or as several words: **`mipskip2_1024+1`** drops two levels from textures
  of 1024 texels and more and one from the rest. Each texture takes the rule with the largest minimum it reaches.
  This is the owner's chosen phone look (2026-11-26, from the before/after sheets: no visible difference by eye).
- Floor: a texture keeps at least 64 texels on its shorter side (`MIP_SKIP_FLOOR`). The skip drops fewer levels, or
  none, rather than go below it, so small art never collapses. A texture without mips is never shrunk.
- The rule is the same for every track, car and texture. Images are kept as they are when:
  - they have no more levels than N;
  - their new size would not hold whole BC blocks;
  - they are arrays or cubes;
  - they live only in the main world, where the CPU reads them at full size.
- Screen art never shrinks: the HUD (OSD scene), the front-end 3D worlds, the livery carousel, the loading screen
  statistics and the results art go through `image_ui` / `image_linear_ui`.
  HUD text is drawn from font files, not DDS, and never passes here.
- No LUT passes here: the tonemapping LUT is Bevy's own, and the car-number LUT is a CPU table. Track and car
  occlusion and light textures do pass; they are low-frequency, the owner's sheets include them, and the HUD's
  `LightMap` cube is both screen art and a cube.
- With the ETC2 path, a shrunk image keys its cache entry by its own levels.
- The words are read once, before the first upload, from the `perf_test` setting. A mid-race change has no effect.
- The `frame_stats` label gains `,mipskip` and the rules, for example `,mipskip2_1024+1_0`.
- The `texture upload summary` line gains `mip_skip=<rules> mip_skipped=<images> mip_skipped_bytes=<bytes>`.
  `upload_bytes` is then the texel memory after the skip, and `source_bytes` the memory before it.
- Expected: less texture memory and bandwidth. Track and car textures of 1024–2048 texels lose 75 % (one level) or
  94 % (two levels) of their bytes. Texture fetch costs less in near, magnified views; the heavy views are far and
  minified, so they gain less. Load time falls by the bytes not uploaded. The look loses sharpness on road markings,
  kerbs and car liveries close to the camera.
- Phone A/B: lean vs `mipskip2_1024+1`, the owner's look; it replaces the three single variants. It becomes the
  Android default (lean) if the phone shows no regression in heavy-view GPU ms, load time and frames ≥ 50 ms. Measure:
  - heavy-view GPU ms when throttled;
  - the summary's bytes;
  - load time, from `loading_stats` / race start.
- Result (F956): neutral on the phone (table below), load time unchanged, so **the mobile preset now starts with
  `mipskip2_1024+1`** (`MOBILE_MIP_SKIP`). An explicit `mipskip` word replaces it, **`mipskip0`** turns the skip
  off for A/B, and `full` drops it with the rest of lean. The desktop has no mip skip unless a word asks for one.
  The phone now prints the `texture upload summary` line too (before, only the enhanced preset did). First phone
  log (APK 28491de6): `source_bytes=235747492 upload_bytes=34117796 mip_skipped=644` of 721 images: texel memory
  235.7 → 34.1 MB (−86 %), as on the PC (236.3 → 34.6).

### Ranked table

Cap 30 (phone session's soak, coordinator 2026-11-26): 28.6 FPS over the race and 1.2 % of frames ≥ 50 ms (cap 60:
7.3 %), but the throttled heavy views still take GPU 29.5 ms and main thread 33.1 ms, so the heaviest minute misses
the 33.3 ms budget. Target: heavy views at about 26 ms GPU or less when throttled, 15–20 % below now. The table is
ranked by that heavy-view GPU time on the warm phone; cuts that also save energy (fewer passes, lower shadow or post
resolution, fewer draws in heavy views) rank first among equals.

Compare rows only within their own pair: between pairs 1 and 2 plain lean got slower (GPU 20.5 to 23.1 ms, heavy 24.0 to 27.4 ms) at the same start temperature and APK, while the owner changed Game Turbo settings (MIUI refresh vote 120 Hz; phone session, 2026-11-26). The cause was DRIG's membership in Game Turbo's game list (MIUI Joyose per-game profile, about +3.4 heavy GPU ms); after the owner removed DRIG from the list, lean was back at 24.1 heavy GPU ms without a reboot (F948). Rows measured after that (pair 3's second half onward) share pair 1's baseline.

Phone, lean base, 1026x480 unless the row says otherwise, ABAB runs of 200 s with matched start temperatures (heat
alone costs about 4 FPS: 33.9 against 37.9 °C at the start). GPU ms and p99 are medians of race seconds 20+; Δ is
against the paired lean run. Lean on the phone (F928 APK, 300 s, coordinator 2026-11-26): 32–38 FPS, GPU 21.5–23.5 ms,
p99 32–38 ms, 0–1.3 % of frames ≥50 ms; `full` 25 FPS, GPU 35 ms.

| Rank | Candidate | Words | Heavy GPU ms, warm | GPU ms | Δ GPU ms | FPS | p99 ms | GPU MHz median | Verdict |
|---|---|---|---|---|---|---|---|---|---|
| – | lean (base) | – | 29.5 (cap 30) | 21.47 | – | 38.1 | – | – | default since F928 |
| drop | size cull, ~8 px | `cull100` | cool 23.16 vs 23.95; warm 27.77 vs bracket 26.60 | 21.53 vs 20.52; warm 27.33 vs 25.70 | cool heavy −0.79 (−3.4 %); warm none | 34.8 vs 37.2 | 35.2 vs 32.5 | unreadable | cool pair: heavy vis −14 %, d_opaque −12 %; FPS mean pulled down by outlier run 2-B. Warm chain (APK 28491de6, lean → cull100 → lean, 39 → 41.8 °C): heavy vis 2001 vs 2080–2432, but GPU no better than the hotter lean run after it (+0.5 GPU, +0.9 heavy ms); hot frames are main-bound (heavy main 34 ms). Not confirmed: dropped |
| ? | size cull, ~4 px | `cull200` | 27.15 vs 27.43 (cool) | 22.73 vs 23.10 | heavy −0.28 (−1.0 %) | 37.9 vs 37.5 | 32.0 vs 32.1 | unreadable | ABAB, start ≤37 °C, 35 heavy s: heavy vis −6 %, d_opaque −4 %; weak, not beyond noise |
| drop | ADPF hints | `adpf` | B = plain lean, 24.38–24.74 | – | – | – | – | unreadable | unsupported here: `adpf version=1 event=open result=error tids=8` (APerformanceHint_createSession returns null on this phone), so the word changes nothing |
| probe | shading upper bound | `lighting` | warm 27.70 → 20.70 (−7.0); cool 23.98 → 16.53 | 20.91 → 15.96 | heavy −7.45 (−31 %) | 36.7 → 42.3 | 32.9 → 29.5 | unreadable | probe only (no light); 33–50 ms frames 2.8 → 0.7 %, heavy main thread 20.5 → 18.2 ms, r_encode 10.3 → 7.8 ms. On the phone's baseline preset this is the two directional lights (shadowed sun, shadowless back fill) and the sun's shadow lookups: no env map exists there |
| drop | no tonemap/dither | `tonemap` | warm 27.70 → 27.61 (−0.1, noise); cool 24.20 → 23.43 | 21.15 → 20.63 | heavy −0.77 (−3.2 %) | 36.3 → 37.0 | 33.8 → 32.5 | unreadable | against the clean pair-3 A run only; nothing left warm, and colours change: dropped |
| probe | fewer rows | `render360` | warm 27.70 → 25.80 (−1.9); cool 24.19 → 21.24 | 20.86 → 19.48 | heavy −2.95 (−12 %) | 37.1 → 37.3 | 32.5 → 32.7 | unreadable | probe only: 44 % fewer pixels for 12 % less heavy GPU, so the heavy frame is mostly not per-pixel work at 480 rows |
| skip | no cube samples | `env_maps` | – | | | | | | no-op on the phone: the baseline preset installs neither the sky IBL nor the scene probe (both need enhanced; PC log `sky_ibl=false`), so there is no map to remove; do not spend a pair on it |
| keep | no cockpit mirror | `mirror` (now the mobile default; `-SetEnv GRID_MIRROR=512x128` = on) | head-cam heavy 24.65 → 19.98 | head-cam 26.2 → 19.7 | head-cam −6.5 (−25 %); other cameras unchanged | ~34–35 both (main-bound) | – | unreadable | redo on APK c2de04b7 with `-PressSeconds 15` (the first pair never reached the cockpit view). The mirror camera draws the whole rear scene to 500 m every frame: heavy vis 2912 → 2183 (−730), d_opaque 108 → 74, heavy r_encode 14.6 → 10.5 ms. Owner (2026-11-27): off is allowed; the mirror-only cuts below fail, so off is the mobile default (F967). Confirmed by p21 (F987, APK 2fde6a80, cool ABAB at 37.8–37.9 °C, lean vs lean + `GRID_MIRROR=512x128`): head-cam GPU median 16.1 vs 23.2 ms (−7.1), FPS 42.0 vs 34.5, 33–50 ms frames 2.8 vs 22.0 %; whole runs 43.9 vs 41.7 FPS; other cameras within 2 ms |
| drop | mirror size cull | `mirror_cull100` | – | head-cam 26.32 vs lean 26.80 | −0.5 | 27.8 vs 27.0 | – | unreadable | p20 (APK b4c1a037, cool, lean/cull100/far200 twice, 36.9 °C starts): 540 fewer visible objects but d_opaque 115 either way; the mirror's cost is not its object count |
| drop | mirror distance | `mirror_far200` | – | head-cam 26.40 vs lean 26.80 | −0.4 | 27.8 vs 27.0 | – | unreadable | p20: neither visible objects nor draws change |
| drop | mirror every 2nd or 3rd frame | `mirror_every2`, `mirror_every3` | – | head-cam: every2 27.8, every3 24.2 vs off 19.2–19.7 (every frame 25.8, p17) | every2 +2.0, every3 −1.6 vs every frame | 24.8 / 27.3 vs off 34.5–36.1 | – | unreadable | cool ABAB on APK b4c1a037 (p18, p19): every2 is slower than every frame, every3 keeps only about 2 of the 6.5 ms; 33–50 ms frames 54.6 / 56.0 %, ≥50 ms 18.7 / 7.3 % (off 0.1–0.3 %), render thread 38.1 / 34.0 ms (every frame 34.7). Toggling the mirror camera's `is_active` costs more than a steady frame; an interval would need the camera kept active and its passes skipped |
| drop | pre-rotation | `-PreRotation` | Δ −0.25 | Δ −0.1 | inside the 0.8 ms spread | – | – | unreadable | p16 pair: neutral; the swapchain stays as it is |
| probe | no shadow casters | `shadows` | warm 27.70 → 25.80 (−1.9); cool 23.95 → 22.99 | 20.93 → 20.07 | heavy −0.96 (−4.0 %) | 36.8 → 38.5 | 33.0 → 31.6 | unreadable | ceiling probe; 33–50 ms frames 2.6 → 1.4 %. Only the shadow pass empties: the main pass still samples the sun's map |
| drop | fast shadow filter | `-SetEnv GRID_SHADOW_FILTER=fast` (mobile default F961–F997, reverted: present stalls) | cool 24.52 → 20.14 | 21.55 → 19.06 | heavy −4.38 (−18 %) | 34.4 → 36.7 | 38.2 → 35.4 | unreadable | ABAB on APK 5dd27572, 60 Hz, starts 36.8–36.9 °C: both B runs beat both A runs; heavy main 23.45 → 21.15 ms, heavy r_encode 11.25 → 9.9 ms, 33–50 ms frames 17.5 → 8.1 %; logs A `filter=1`, B `filter=3`. 1 + 8 compares per fragment instead of up to 108; keeps 4.4 of the ~5 ms the lookups cost (`-Shadows off` −6.9) with the sun shadows kept. Made the mobile default (F961), reverted in F997: every phone run with `filter=3` has ~400 ms present stalls, see batch 4 below |
| keep | mip skip 2 ≥1024, 1 rest | `mipskip2_1024+1` (now the mobile default; `mipskip0` = off) | cool 24.74 → 24.41 (−0.3, noise) | 21.23 → 21.09 | heavy −0.33 (−1 %) | 35.0 → 35.4 | 37.4 → 37.2 | unreadable | ABAB on the phone: neutral, no regression; load time the same (~21.9 s); logs `mip_skip rules=2_1024+1_0 floor=64`. Owner's look; made the mobile default (F956) for memory and bandwidth headroom, not for GPU ms |
| probe | no back fill light | `-SetEnv GRID_BASELINE_FILL=off` | cool 24.80 → 23.23 | 21.52 → 20.41 | heavy −1.57 (−6 %) | 34.9 → 36.8 | 37.3 → 34.9 | unreadable | redo ABAB on APK 1546e211, all 60 Hz, starts 36.8–37 °C: both B runs beat both A runs on GPU ms; 33–50 ms frames 16.3 → 8.1 %, heavy main 22.7 → 21.7 ms, heavy r_encode 11.4 → 10.8 ms; logs confirm fill linear in A, off in B (first partial pair: −1.2). Small but consistent, and not usable as it is: `off` also drops the fill's ambient (race 1881 bluish → plain white 450), so every shaded side darkens (sheets `local/shot/owner/fill-{race,derby}-{600,1500}.png`). Only the back directional light costs GPU time (the ambient is a uniform); it shines from below the horizon, opposite the sun, so a fold into the ambient would brighten the ground and also changes the look. Parked behind the shadow filter |
| probe | no sun shadow map | `-Shadows off` | cool 23.88 → 17.02 | 21.03 → 16.59 | heavy −6.86 (−29 %) | 35.8 → 40.3 | 36.2 → 34.6 | unreadable | ABAB, APK 1546e211, 200 s: both B runs beat both A runs; no `d_shadow` draws in B; 33–50 ms frames 11.2 → 3.9 %, heavy main thread 22.5 → 19.4 ms, heavy r_encode 10.6 → 8.4 ms. Caveats: run 1 got 120 Hz from MIUI after a reboot, run 3's lean had a high 33–50 ms share. Nearly all of `lighting`'s 7 ms: with `shadows` (−1 to −1.9, the shadow pass) the main pass's shadow lookups cost about 5 ms. Look cost: no sun shadows |

Batch 1 on the phone (APK f48e928c, phone session 2026-11-26): lean A against lean plus the word, 200 s runs
started at 36.7–37.0 °C, cap 60 at 60 Hz. The first runs were slower because DRIG was on the MIUI Game Turbo list;
the owner removed it, and the clean A runs took 23.9–24.2 heavy GPU ms. The Adreno clock files were unreadable.
One `adpf` B run lost the device during loading (DeviceLost at 16.8 s after a 2.7 s frame, then a panic in a
wgpu destructor, wgpu-core queue.rs:208 / wgpu-hal native.rs:387); its rerun was clean, 1 of 73 logs.

Warm chain (phone session, 2026-11-26): the same APK, seven 200 s runs back to back without cooling (start
39.6–39.9 °C, end 40.6–41.0 °C), in the order warm-up, lean, `lighting`, `render360`, `shadows`, `tonemap`, lean.
Heavy seconds are the 62 heavy seconds of the two lean runs. Lean drifted 1.2 ms between its two runs (28.30 / 27.10),
so differences under about 1 ms are noise.

| Run | FPS | GPU ms | Heavy GPU ms | Heavy main ms | p99 ms | 33–50 ms frames | ≥50 ms frames |
|---|---|---|---|---|---|---|---|
| lean (mean of 2) | 28.0 | 25.49 | 27.70 | 34.0 | 44.4 | 67 % | 1.4 % |
| `lighting` | 32.1 | 19.95 | 20.70 | 29.4 | 38.4 | 31 % | 0.1 % |
| `render360` | 28.2 | 24.11 | 25.80 | 33.5 | 43.9 | 67 % | 0.7 % |
| `shadows` | 29.4 | 24.55 | 25.80 | 32.6 | 42.5 | 55 % | 0.2 % |
| `tonemap` | 27.8 | 25.61 | 27.61 | 33.7 | 44.6 | 72 % | 0.9 % |

Warm, the main thread decides: heavy main rises to 34.0 ms (cool 20.6) while heavy GPU is 27.7, so `render360`
saves 1.9 GPU ms and no FPS. `shadows` and `lighting` also cut the heavy main thread (32.6 and 29.4 ms: fewer shadow
draws and light work to prepare), which is why they are the only words that raise warm FPS. `tonemap` keeps nothing
warm and is dropped. GPU cuts pay off on the warm phone only together with the main-thread work (CPU session).

Reading: no batch-1 word is a free lean default. `tonemap` (−0.77) and `shadows` (−0.96) are small and change the
look; `cull100` (−0.79 cool) did not hold in its warm repeat (dropped, F961). The big remaining cost is
lighting: −7.45 heavy ms, of which the shadow pass is about 1. On the baseline preset the rest is the per-fragment
work of the two directional lights (`main.rs`: the shadowed sun and, with `GRID_BASELINE_FILL` linear, the
default, a shadowless back fill from opposite the sun) and the sun's cascade lookups. Batch 3 splits it with two
start-up probes the phone bench already supports: `-SetEnv GRID_BASELINE_FILL=off` (no fill light; the ambient
falls back to the plain white 450, a uniform of the same cost) and the new `-Shadows off` (`[video] shadows = off`: the sun spawns without a
shadow map). If the fill costs milliseconds, a mobile fill folded into the ambient term is the candidate; if the
lookups do, a cheaper mobile shadow sample is.

Batch 3 result: the lookups. `-Shadows off` cuts 6.9 heavy GPU ms, the fill 1.6 (redo pair). The shadow pass is 1–2 of those, so about 5 ms is the main pass sampling the sun's maps. The cause is
the layout's filter (`shadow_layout.rs`, SUN_SHADOWS 2.6): the phone's `low` quality runs high's
`csm_wedge_shadow_1` with `csm_smooth`, a 3×3 tent of rotated discs per fragment: the world cascade takes
9 × 4 hardware compares (72 in the cascade overlap), the car map 9 × 8 = 72 inside its box, each with a sin/cos.
`hard_shadows` in `lean` does not reach it: `ShadowFilteringMethod` only applies to Bevy's own filter (mode 0).
Batch 4 probe: `-SetEnv GRID_SHADOW_FILTER=fast` (filter 3): medium's single world tap and the car's disc once at
the pixel's angle without the smooth, 1 + 8 compares instead of up to 108. It keeps the sun shadows; the look
sheets are `local/shot/owner/shadow-*.png` (phone now / fast / off, baseline 1026×480). The desktop default is
unchanged (filter 1 at high; identity check in the F entry).
Batch 4 result (F961): `fast` keeps 4.4 of those ~5 heavy ms (ABAB, both B runs beat both A runs), so **the mobile
preset now takes filter 3 by default** (`shadow_layout::filter_mode`); `-SetEnv GRID_SHADOW_FILTER=original` gives
the phone the quality's filter again for A/B. Sun shadows stay; edges are harder (sheets above). The desktop keeps
the quality's filter. Warm repeat (APK 28491de6, back to back, 38.9 → 42.2 °C, throttled): fast still wins but by
about 1 GPU ms (25.49 against 26.50 for the bracketing lean runs, heavy 26.47 against 27.17), because heavy main is
about 33 ms in every hot run: there the CPU sets the frame.
Reverted (F997, owner's APK 31a276ca: "many strong freezes at the start of the race" and new flashing
artefacts). The race log's slowest frames are all inside `r_present` (vkQueuePresentKHR): 407.8 ms at 58.4 s,
400.8 ms at 78.9 s, 385.0 ms at 177.2 s, 478.8 ms at 220.1 s, with GPU pass timings normal (`gpu_ms` ~15,
`g_bad=0`). Over every phone log on this PC (owner reports, `local/android-logs`, the executor's bench logs),
present stalls over 150 ms by baked filter: `filter=1` 0 in 118 runs (~27,000 s, revisions f48e928c to 28491de6,
57c966e1 included); `filter=3` 240 in 82 of 92 runs (~24,000 s: the 5dd27572 and 28491de6 fast arms and every
run from c2de04b7 on). The lean arms of the same APK (5dd27572) had none. Interpretation, not verified: the fast
variant's shader triggers an Adreno 740 driver fault and recovery of ~0.4 s in present, and the recovery frames are
the flashes (the bench logcat holds only the `grid` tag, so there is no kgsl line to prove it; the PC cannot show
it). Every build takes the quality's filter again (`shadow_layout::filter_mode`); `fast` stays a research switch.
The phone gives back the ~4 heavy GPU ms (about 2 FPS cool).

Halves (L25/L26, F1375): APK 0cf6b488 (4f0f9559, bundled profile), Donington bench, 200 s, 2 runs per arm, starts
30–37 °C. `GRID_SHADOW_FILTER=world_tap` (filter 2: medium's single world tap, car smoothed) and `car_once`
(filter 4: the car's disc once, world smoothed) each had one present stall ≥150 ms in two runs; default (filter 1)
and `bevy` (filter 0) none. Neither half repeats `fast`'s rate, so the stalls need both halves together, or were
never the shader. GPU median (`gpu_ms`): default 53.5/52.1, `world_tap` 46.8/46.8, `car_once` 48.0/48.1, `bevy`
44.0/36.9; median FPS 17.7/18.3, 20.3/20.3, 19.4/19.8, 21.3/24.9. Absolute levels are about twice the GPU time of
the 2026-11-25 logs (1a741c53: `gpu_ms` 21.9, `g_transp` 1.35; here `g_transp` 31–36): not explained, not bisected.
Before a halve becomes a phone default it needs zoomed crops against filter 1 and a longer stall count.

**`car_once` is the phone's default since 25 December 2026** ([F1822](../log/F1822.md)): 37.3 instead of 32.9 FPS on Donington, 22.6 instead
of 26.9 GPU ms, no visible change in matched crops, 5 stalls in 565 s against 4 in 765 s with filter 1. The owner accepts
the look of `fast` too, but it had 13 stalls in 569 s. `GRID_SHADOW_FILTER=original` gives filter 1. A player who sets the
shadows to medium keeps filter 2 as on the desktop.

`-RenderHeight auto` on the phone (lean, 200 s, APK 28491de6): rows fall to 480 in the first 15 s and stay there
(184 of 196 rows at 1026×480), so a player on auto gets the bench's fixed 480 (FPS 35.3, heavy GPU 25.39, the
same as fixed-480 lean). Every step came from load and countdown hitches (frame_ms 45–75 with work_ms about 2),
and a 35 FPS race never qualifies for an up step (`on_time_ms` 17.2 at 60 Hz).

Mirror (redo, APK c2de04b7, `-PressSeconds 15`): the rear-view mirror costs 6.5 GPU ms whenever the head-cam
shows it, a quarter of that view's frame, because its camera (15°, 512x128, `cockpit.rs`) draws everything behind
the car to 500 m every frame: +730 visible meshes and +34 opaque draws. Whole-run FPS did not move (main-bound,
34–35 either way), so this is GPU and energy headroom for the head-cam. Turning the mirror off removes a feature
and stays the owner's call. Three mirror-only perf_test words keep it and cut its cost, none in `lean` and none
touching the driving view or the desktop: `mirror_cullNNN` (a size cull applied to the mirror's visible list only:
a static mesh's diameter in the target is about 972 · radius / distance pixels, so `mirror_cull100` drops those
under about 10 target px, a few screen px of the small on-screen mirror), `mirror_farNNN` (a shorter visibility
distance) and `mirror_everyN` (an update interval; GPU frames then alternate, so its 33–50 ms share decides it).
Owner decision (2026-11-27): on the phone the mirror may be switched off entirely, or updated every 2nd or 3rd
frame if that gives a good result (between updates it keeps its last picture). Batch 7 therefore measures
`mirror_every2` and `mirror_every3` against `mirror` (off) on cool head-cam ABAB runs; an interval that keeps most of
the 6.5 ms without visible stutter becomes the mobile default, otherwise off does. The two detail cuts are the
fallback.

Batch 7 result: neither works. `mirror_every2` is slower than every frame (head-cam GPU 27.8 against 25.8) and
`mirror_every3` keeps only 1.6 of the 6.5 ms, both with many more ≥50 ms frames (18.7 and 7.3 % against 0.3 % off):
switching the mirror camera's `is_active` on and off costs more than a steady frame. The fallbacks `mirror_cull100`
and `mirror_far200` save at most 0.5 ms (p20): the mirror's cost is fixed per-view work, not its objects. So **the
mobile preset has no mirror pass** (`cockpit::default_mirror`); the glass shows the pass's clear colour at the
mirror's half tint. The desktop keeps the original's mirror. What the fixed per-view cost is (Bevy's per-view
shadow cascade passes, which `no_mirror_shadows` empties but does not skip; the view's own HDR and tonemapping
targets; the extra opaque draws of near geometry) is not measured; a mirror kept on the phone would need that
found first.

Confirmation (p21, F987, APK 2fde6a80 built from main after F967, cool ABAB, `-PressSeconds 15`): with the
mirror off the head-cam GPU median is 16.1 ms against 23.2 ms with `GRID_MIRROR=512x128`, so the mirror cost 7.1 ms,
a little more than the 6.5 ms estimated before. Head-cam FPS rose from 34.5 to 42.0 and its 33–50 ms frames fell from
22.0 to 2.8 %; whole runs 41.7 → 43.9 FPS. The log lines confirm both arms (`cockpit_mirror off glass=3`).

## 11. The December GPU regression (2026-12-12)

Phone bench runs at 4f0f9559 (F1375) took twice the GPU time of the 2026-11-25 and 2026-11-27 logs (52 against
17–22 ms per frame). The extra time was in `g_transp`, which spans every main-pass system after the opaque pass
(`frame_split.rs`), and partly in `g_pre`.

Cause. `crowd_pairs.rs`, added by ff3a9d95b on 2026-12-07 ("Integrate owner-accepted ordinary graphics"), runs
when the main view has no MSAA, no deferred prepass and no temporal jitter, which describes the mobile base. It
replays the whole Opaque3d and AlphaMask3d phases twice more into its own Rgba16Float and Depth32Float targets,
then adds two full-screen resolve and merge passes, so the crowd cards get two-sample edges. On a tiled GPU this
roughly triples the main pass. The desktop with MSAA never runs it.

Measured on Donington (Xiaomi 13 Ultra, bundled profile APK e11e6a879 plus this change, 200 s, `-PerfTest ''`,
1026x480, starts at 33–37 °C). A is the mobile base, with the skip. B is the same with the replay on
(`GRID_PERF_TEST=crowd_pairs`, so the log prints `crowd_paired_coverage`):

| arm | runs | GPU median ms | `g_transp` | `g_pre` | `g_opaque` | median FPS |
|---|---|---|---|---|---|---|
| A (skip) | r1, r3, r6 | 22.0 / 23.7 / 22.4 | 2.1–2.2 | 4.3–4.5 | 13.5–13.7 | 31.6 / 29.6 / 30.0 |
| B (replay) | r5, r7 | 57.2 / 50.7 | 35.9 / 31.3 | 4.9 / 4.1 | 14.4 / 12.4 | 16.5 / 18.3 |

Runs r2 and r4 were meant as B, but ran with the skip. The bench wrote the word to bench.ini, and the
hosted race lost it (see "Bench words" below). They count as two more A runs: 23.8 and 23.4 ms.

Fix. `perf_test::Switches::MOBILE` now has `no_crowd_pairs`, and `crowd_pairs::SKIP` makes `draw` a no-op. The
word `crowd_pairs` gives the replay back. The desktop base (NORMAL) and `lean` keep it. The phone's crowd edges
fall back to the single-sample edges of the main pass. A matched 3x crop of the grandstand's top edge
(`local/gpu-regress/shots/crowd-edge-A-vs-B.png`, frames about a metre apart) shows no difference visible by eye:
at 480 rows the upscale blur dominates the edge.

Remainder against 2026-11-27 (31a276ca: GPU 17.4, `g_pre` 0.8, `g_transp` 0.8, `g_post` 0.1): about 5 ms, almost
all from 23712781e (2026-12-09, "Enable source Type2 postprocessing in ordinary races"). On the phone, the Type2
grade gives the main view HDR and a `MotionVectorPrepass` for the source motion blur:
- "early prepass": about 0.7 ms, 1.2 M fragments;
- `bin_unpacking`: up 0.36 → 2.0 ms;
- `g_post`: up 0.1 → 0.7;
- `main_transmissive_pass_3d`: a new 0.2.

This is an owner-accepted look feature, not a defect. Not measured: the phone without motion blur (no motion
prepass) or without Type2. The first needs no new word: `[graphics] motion_blur = off` removes the prepass and
keeps the grade (row 495). Only a run without the whole grade needs a perf word, because the grade is chosen at
start. Ranked next steps: [ANDROID_OPTIMIZATION_LEADS.md](ANDROID_OPTIMIZATION_LEADS.md).

Bench words, fixed by F1395. From 2026-11-30 (F1023) every Android race,
the bench's included, and a desktop launcher race (`--settings`) build in the one-window host. The loading
screen builds beside the race with the host's flags, without the race's `--settings` files. When its settings
load landed first, it fixed the set-once `settings::DIAGNOSTICS`, and the race's bench.ini `[diagnostics]`
were lost. Those were `perf_test` and also `autopilot`, `pre_rotation` and `sustained_performance`. A race's
load now replaces the diagnostics (`settings::load_race`). In this series r2 and r4 lost their word.
Autopilot was lost in every run except r5, so the player's car stayed on the grid in r1–r4, r6 and r7.
The parked pair A (r1, r3, r6) against B r7 (50.7 ms) still shows the replay's cost.
