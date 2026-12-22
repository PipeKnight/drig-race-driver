# Android optimisation leads from the owner's other porting projects

22 December 2026, Claude Code. The owner keeps notes on other racing-game ports, mostly PS2 titles, including
an Android port measured on the same phone DRIG uses (Xiaomi 13 Ultra, Adreno 740). This page ranks what
those notes suggest for DRIG's Android goal of 40+ FPS without dips.

This was a reading study. Nothing here was built, run or measured on a phone. "Measured" always names who
measured it. "Guess" marks an estimate made for this page. DRIG's own phone figures are in [ANDROID_GPU.md](ANDROID_GPU.md) and
[ANDROID_CPU.md](ANDROID_CPU.md).

Note sources are named by file inside the private notes folder: `android/` is the Android port's own reports,
`research/` the survey of other Android ports (often a developer's claim, marked "claim"), `qa/` desktop tests.

## 1. Result

| Rank | Lead | Expected gain on the phone | Confidence | Effort | Row |
|---|---|---|---|---|---|
| 1 | Opponents' car parts are treated as small roadside props, so batching and low-detail levels never start | about 2 ms on the render thread, fewer triangles | cause confirmed on the desktop proxy, which showed no gain in frame time; phone run open | S | 355 |
| 2 | Source motion blur needs an extra geometry pass | up to about 5 ms GPU | medium | none to test; owner decides | 495 |
| 3 | The 110 m prop limit fades by dithering, which puts `discard` into opaque shaders | 0.5–2 ms GPU (guess) | low to medium | S | 496 |
| 4 | Bench cannot see CPU clock limits or repeat one frame | none itself; makes the other results trustworthy | high | S–M | 497 |
| 5 | Depth and colour are stored and loaded between passes | 0.5–2 ms GPU (guess) | medium | M | 498 |
| 6 | Android release build uses cargo's default optimisation | 2–5 % CPU (guess) | low | S | 499 |
| 7 | Dynamic height stays at 480 rows for a small saving | sharper picture, no FPS | medium | S | 202 |
| 8 | About 237 small buffer writes per frame | 0.5–1.5 ms render thread (guess) | low to medium | M | 500 |
| 9 | Render thread repeats many small indirect draws | larger than 2 ms possible (guess) | medium | L | 469 |
| 10 | Every pass reads the full vertex | 1–3 ms GPU (guess) | low | L | 501 |
| 11 | Hot shaders branch at run time, in 32-bit floats | 1–2 ms GPU (guess) | low | M | 502 |
| 12 | Two frames in flight while the GPU is the limit | no FPS, less input lag | medium | S | 489 |
| 13 | Pipeline compiles on Adreno are not measured | fewer hitches, no average FPS | medium | S | 444 |

Suggested order: fix 1; run the A/B of 2; add 4 before the finer comparisons; then 3 and 5.

Two facts from DRIG's own measurements shaped the ranking:

- **The heavy frame is mostly not limited by pixels.** The `render360` test drew 44 % fewer pixels and saved only
  12 % of GPU time ([ANDROID_GPU.md](ANDROID_GPU.md) section 10). If cost were linear, only about 27 % of the
  frame would scale with pixels (interpretation). Leads that cut geometry, draws and passes therefore rank above
  leads that make each pixel cheaper.
- **CPU times on this phone depend on GPU load.** In the Android port, removing the GPU work cut main-thread time from
  32.99 to 16.41 ms and render-thread time from 23.05 to 9.68 ms (`android/stage-1`, measured). The main thread also moved
  to the fastest core and its clock rose from 1.92 to 2.59 GHz, which explains part of it. A GPU saving may shorten
  DRIG's 20 ms threads in the same way (interpretation).

## 2. Leads in detail

### 1. Opponents' parts are treated as roadside props (row 355)

**What I found in DRIG.** This is the cause of row 355, found by reading the code and confirmed on the desktop proxy (F1665): with the parts
treated as cars, all 1,378–1,385 of them batch into 226–233 batches, against none before. Visible parts fell by about a fifth, but
the predicted phone frame did not move beyond the noise (68.0 → 69.4 ms, limit 5.3 ms, three runs each). The phone gain is not
measured yet. The text below describes the code before the fix.

- The mobile preset turns on `small_casters` and `far_props`. `perf_test::apply`
  (`crates/grid-app/src/perf_test.rs:785-858`) applies them to every mesh with a radius below 4 m unless it has
  `MovingPart`.
- Only the player's car has `MovingPart` (`scene_setup.rs:763`). Opponents' parts have `OpponentPart`
  (`scene_setup.rs:908`, `:1032`).
- So opponents' parts on the default layer get `NotShadowCaster` and a 110 m `VisibilityRange`.
- `car_batch::refresh` refuses a part with a range, or without a shadow of its own when its group has no shadow body
  (`crates/grid-app/src/car_batch.rs:465-500`). Too few parts qualify, so each car is held out of the batch.

That matches the row's log: `batched=0 batches=0` and every car at its highest detail. It also means
opponents' individually drawn parts fade out at about 110 m on the phone (from code, not seen). The F928 note that
car parts are excluded holds only for the player's car.

**What the notes add.** Skipping unchanged state and drawing fewer items is the most common confirmed win in
`research/ps3` and `research/ps2-native`. Full car and scenery detail cost one port 32 % more triangles, 25 % more
draws and 1.4 ms (`research/ps2-native`, claim, another phone).

**Expected gain.** On desktop, batching cut opponents' draws from 961 to 375 plus 108 batches and saved about 1 ms on
the render schedule; [PERFORMANCE.md](PERFORMANCE.md) estimates about 2 ms on the phone (F584). Low-detail
levels cut the grid-start frame from 1.59 to 1.38 million triangles (F609). Opponents beyond 110 m would be drawn
again, which costs part of that.

**Fix.** Treat `OpponentPart`, `Batch` and `ShadowBody` entities as cars in `perf_test::apply`, with a unit test. Damaged
and loose parts still leave the batch, so the damage model does not change.

**Player sees.** Opponents stay visible beyond 110 m. Low-detail cars appear at a distance, as on desktop.

**First test.** Desktop, `GRID_MOBILE_PRESET=1` and `[diagnostics] present_trace = on`: the refusal reason should be 4
(range) before the fix, and `batched` should be above 0 after it. Then a phone A/B of the grid start and a steady lap.

**Desktop.** No gain: its default preset already batches.

### 2. Phone without the source motion blur (row 495)

**DRIG today.** The Type2 grade adds `MotionVectorPrepass` for motion blur
(`crates/grid-app/src/graphics.rs:955-977`). [ANDROID_GPU.md](ANDROID_GPU.md) section 11 puts about 5 ms on that
change as a whole: `g_pre` 0.8 → 4.3–4.5 ms, `g_post` 0.1 → 0.7 ms and a new transmissive pass of 0.2 ms.

**What the notes add.** Two ports gained most from removing whole passes. One went from 32–33 to 19–19.6 ms by merging a
blend into the final pass (`research/ps2-native`, Mali-G615, claim).

**Expected gain.** Up to about 5 ms GPU, mostly `g_pre`. Part of it may belong to the grade, or to a different scene: the
two compared runs were days apart, and in the later ones the player's car stayed on the grid.

**First test.** No code change is needed. `[graphics] motion_blur = off` already removes the prepass and keeps the colour
grade (`crates/grid-app/src/route_lighting.rs:113-120`). Section 11 said a new test word was needed; that is true only for
a run without the whole grade. `tools/android_bench.ps1` does not write a `[graphics]` section yet, so it needs one small
parameter. Compare on and off in three alternating pairs at the same start temperature. Check that windows and thin
geometry look the same, because `native_glazing.rs` also uses the motion buffer.

**Player sees.** No motion blur at speed. The look was accepted by the owner, so making this the phone's default is an owner
decision. The player can already choose it in the Video settings.

**Desktop.** The same setting works there; the default would stay on.

### 3. Hard distance limit instead of a dithered fade (row 496)

**DRIG today.** `mobile::far_range` fades props between 100 and 110 m (`crates/grid-app/src/mobile.rs:116`). Bevy gives
every mesh with such a fade the `VISIBILITY_RANGE_DITHER` pipeline
(`third_party/bevy_pbr/src/material.rs:1198-1200`, `prepass/mod.rs:1096-1098`). Its shader contains `discard`, at every
distance and not only inside the fade. On Adreno `discard` weakens early depth rejection
([ANDROID_GPU.md](ANDROID_GPU.md) section 3).

**What the notes add.** `android/stage-3a` gained most by running the depth test first and dropping unused shader states:
45.39 → 29.01 ms (measured, same phone, but a compute rasteriser). The notes do not measure `discard` itself.

**Expected gain.** 0.5–2 ms GPU is a guess. `g_opaque` is 13.5 of about 22 ms, and most props are in it. Fewer pipeline
variants would also shorten warm-up.

**Fix.** Use a range without a fade on the phone. Bevy then keeps the plain pipeline.

**Player sees.** Small props appear at 110 m at once instead of over 10 m. At 480 rows this may be hard to notice; it needs
one matched clip.

**First test.** Put the hard limit behind a test word and compare `g_opaque` in alternating pairs. Do lead 1 first, because
opponents currently use the same pipeline.

**Desktop.** No change: the default preset does not set this limit.

### 4. A bench that sees clocks and repeats a frame (row 497)

**What the notes measured.**

- On this phone the CPU limits dropped from 2,592/2,227 to 1,920/1,843 MHz at a battery temperature of 37.0–37.5 °C, while
  Android's thermal status stayed 0 (`android/stage-3a`, `stage-3b`). Status and temperature alone did not reveal it.
- Under severe heat, identical runs differed by up to 42 % (`android/stage-3a`). Even in a normal series, neighbouring identical
  runs differed by up to 10.8 %, so the port moved to three processes per arm (`android/stage-2`).
- Repeating the work of one saved frame and removing parts of it was stable within about 0.5 % (`android/stage-0`).
- An average of 60 FPS hid missed images: 2,244 of 2,400 were shown (`research/ps2-native`, claim).

**DRIG today.** `tools/android_bench.ps1` waits for a battery at or below 40 °C and samples the GPU clock, which this phone
does not let it read. It does not log CPU limits. F927 is the case where this matters: with only cars drawn, the GPU
still took 21–27 ms, and a fixed cost could not be told from a lower clock.

**Work.**

1. Log `scaling_max_freq` and `scaling_cur_freq` per CPU policy once a second. Mark the run invalid when a limit changes.
2. Start at or below 37 °C. Compare as AB, BA, AB. Accept only if every pair improves and the median beats A/A noise.
3. Report p95, p99 and the mean of the worst 100 consecutive frames beside the median.
4. Add a `[graphics]` parameter (lead 2).
5. Add a frozen-frame mode: stop the simulation and camera at a fixed tick, keep rendering, and switch one item at a time.

**First test.** Two identical runs should agree within 5 %.

**Desktop.** The frozen-frame mode helps there too.

### 5. Fewer stores and loads between passes (row 498)

**DRIG today.** The opaque, transmissive and transparent passes are separate and always store depth
(`third_party/bevy_core_pipeline/src/core_3d/main_opaque_pass_3d_node.rs:65`,
`main_transparent_pass_3d_node.rs:119`, `third_party/bevy_pbr/src/transmission/node.rs:99`). Colour is always stored
(`third_party/bevy_render/src/texture/texture_attachment.rs:54`). [ANDROID_GPU.md](ANDROID_GPU.md) section 9 lists this
as later work; nobody has measured it.

**What the notes add.** A pass restart cost about 0.5 ms on a Mali-G52, and writing targets back plus texture decoding about 4 of 12–16 ms on a
Mali-G720 (`research/ps1`, `research/ps2-native`, claims). Vendor tests on a Mali-G76 cut tile work by about 55 % by merging
passes.

**Expected gain.** 0.5–2 ms is a guess. At 1026 × 480 each attachment is only 2–4 MB, so the gain comes from fewer
restarts rather than bandwidth.

**Work, cheapest first.** Discard depth in its last reader; skip clears that a full-screen pass overwrites
(`tonemapping/node.rs:112`); skip empty passes; then record opaque and transparent draws in one pass when nothing samples
colour or depth between them.

**Player sees.** Nothing if correct. The risk is a later effect that still reads depth, such as smoke or glass.

**First test.** Phone A/B of depth discard alone, with validation on in a desktop run first.

**Desktop.** Little or no gain on NVIDIA; some on Apple GPUs.

### 6. Android build profile (row 499)

**DRIG today.** `Cargo.toml:18-26` has no `[profile.release]`, and `tools/build_android.ps1:212` passes no target CPU. The
APK therefore gets 16 code units, no cross-crate link-time optimisation and generic ARMv8.

**What the notes add.** Nobody isolated link-time or profile-guided optimisation. Two ports used them with other changes
(`research/ps2-native`, `research/ps3`). In the Android port, `-O3` over `-O1` gave only about 1–3 % (`android/stage-1`, single runs).

**Expected gain.** 2–5 % of CPU time is a guess. It matters because both threads are at about 20 ms.

**Work.** A separate Android profile with thin link-time optimisation and one code unit. Set a target CPU only if the oldest
supported phone has the features. The Android compile is already short of memory (row 421), so run it alone.

**Risk.** Slower builds. Rust does not merge float operations by itself, so the simulation should not change; the
identity checks must confirm that.

**First test.** Two APKs from one commit; compare `main` and `render` ms with CPU limits logged.

**Desktop.** The same profile idea may help; test it separately.

### 7. A dynamic height that fits the reachable rate (row 202)

**DRIG today.** Dynamic height aims at 60 FPS (`TARGET_MS`, `crates/grid-app/src/render_scale.rs`). The phone cannot reach
that in a race, so it stays at the 480-row floor.

**What the notes add.** Change resolution only when the GPU is the limit, wait before raising it, and ignore pauses and loading
(`qa/scale-recovery`, desktop, measured). One feasibility note adds that a CPU limit is no reason to lower it.

**Expected gain.** Sharpness, not FPS. Going from 480 to 360 rows saved only 12 %, so going from 480 to 540 may cost
about 1–2 ms (interpretation). It becomes affordable after leads 1–3.

**First test.** Fixed 480 against fixed 540 rows on the phone, after leads 1–3 land.

**Desktop.** Row 202 already covers fast displays.

### 8. Fewer small buffer writes (row 500)

**DRIG today.** A phone run logged about 237 queue writes per frame and 2.06 ms per mesh-uploader call
([GRAPHICS_PLATFORM_RESULTS.md](GRAPHICS_PLATFORM_RESULTS.md), F1642). That run was too hot to count as a baseline.

**What the notes add.** wgpu copies each write through a staging buffer even on shared memory (`research/android-gpu`).
Merging neighbouring upload jobs cut them from 2,248 to 672 in one recorded frame (`android/stage-3b`, measured; those are
compute jobs, and I found no confirmed live gain). The Android port's whole frame of about 330 commands and 3 MB needs 0.47–0.49 ms for writes, 1.31–1.49 ms
for encoding and 0.46–0.57 ms for submission.

**Expected gain.** 0.5–1.5 ms on the render thread is a guess. Dents and ghosts should gain most.

**First test.** Repeat the F1642 run cool, with writes grouped by caller. Continue only if writes exceed 1 ms.

**Desktop.** Yes, a small CPU saving.

### 9. Fewer indirect draws and passes (row 469)

DRIG makes 1,500–2,700 indirect draw calls per frame with 3–4 draws each, replayed by about seven passes (F1595, desktop).
The phone's render thread spends about 10 ms on encoding. Its GPU also pays for this: `bin_unpacking` rose from 0.36 to
2.0 ms with the motion prepass. The notes agree on the direction but offer no matching renderer. Row 469 already has the
plan. The phone adds one check: whether Adreno 740 supports the binding limits that plan needs. Lead 2 removes one full
replay for free.

### 10. Smaller vertices for depth-only work (row 501)

**DRIG today.** Each mesh has one interleaved buffer of 32-bit floats, up to about 72 bytes per vertex
(`crates/grid-app/src/static_batch.rs:100-104`, `:452-456`). Shadow, prepass and tile binning need the position (and
sometimes one texture coordinate) but step over all of it.

**What the notes add.** Google measured vertex reads during binning falling from 27 to 6.5 GB/s with a separate position
stream on a Pixel 4 (`research/android-gpu`). That is bandwidth, not FPS.

**Expected gain.** 1–3 ms is a guess. Less bandwidth also means less heat.

**Cost.** High: Bevy 0.19 allows one vertex buffer per mesh and has no compressed attributes. A first step is to drop
attributes a material never reads.

**First test.** On the phone, compare the scene with 24 unused bytes added per static vertex. If that changes nothing, close
the row.

**Desktop.** Possibly on integrated GPUs.

### 11. Specialised and half-precision shaders (row 502)

**What the notes add.** Shader variants with only the active states gave the Android port its largest gain (45.39 → 29.01 ms),
and sharing address work between texture taps gave 28.74 → 22.39 ms (`android/stage-3a`, measured, compute). Moving
parameter reads from the fragment to the vertex shader gave 45–47 → 50 FPS elsewhere (claim, Mali).

**DRIG today.** Bevy already specialises by material key, and unchecked shaders are on
(`third_party/bevy_render/src/renderer/render_device.rs:85`), so the largest effects in the notes do not repeat here.
Half precision is still open in ANDROID_GPU.md section 9. Shadow lookups in the main pass cost about 5 ms.

**Expected gain.** 1–2 ms is a guess, because only about a quarter of the frame scales with pixels.

**First test.** One shader only: the track surface, with constant uniforms turned into shader variants, on a frozen frame
(lead 4). The faster shadow filter was reverted for present stalls (F997), so check the stalls as well as the average.

### 12. One frame in flight (row 489)

The Android port kept the same frame rate with one queued frame instead of two, and its input delay fell from 156.8 to
128.3 ms at p95 (`android/stage-1`, measured at about 20 updates per second). DRIG has `[video] frame_latency`
([ANDROID.md](ANDROID.md)), but I found no phone comparison. Near 40 FPS it may cost throughput, because the CPU then waits for
the GPU. Test: three alternating pairs with `frame_latency` 1 and 2; compare FPS, p99 and frames over 50 ms. Keep 2 if FPS
falls by more than 1 %. Desktop has the same setting.

### 13. Pipeline compiles on Adreno (row 444)

On this phone 21 compute pipelines took 2.61 s to create, about 124 ms each, with no effect on average speed afterwards
(measured). Other ports reported 23–51 ms stalls from compiles during a race, and stalls of 100 ms or more falling from 21 to 2 in
a 60 s run with a disk cache (claims). DRIG already warms up behind the loading screen and saves a cache. What is missing is
the phone measurement in row 444. Add to it: cold and warm warm-up time, and the number of pipelines created after the start.

## 3. The jump in GPU time

The log's open item said the December rise from about 22 to 50 ms was "not bisected". That is out of date.
[ANDROID_GPU.md](ANDROID_GPU.md) section 11 explains it (F1389, F1395):

- The crowd edge pass replayed the opaque scene twice. The mobile preset now skips it, and the frame is back to 22–24 ms.
- About 5 ms remain from the Type2 grade and its motion prepass. That is lead 2.

The notes contain one matching warning: a full-screen or replayed pass costs far more on a tiled GPU than on a desktop card.

## 4. Mali and the "Resource does not exist" panic (row 494)

The notes do not explain this panic. A search of every note found neither the message nor a confirmed cause of a Mali crash.
Mali appears only in other developers' reports, about speed. Row 494 stays open and needs the player's log.

## 5. Already tried or already in DRIG

Do not repeat these without new evidence:

| Idea in the notes | DRIG's result |
|---|---|
| Pin threads to fast cores | No gain, off by default. The notes agree: one developer reports worse results from pinning (claim) |
| Performance hints (ADPF), thermal governor, sustained mode | Neutral, worse or not supported on this phone |
| Fewer submits | DRIG already sends about 27 command buffers in about one submit |
| Record commands on several threads | In use (F965) |
| Reuse bind groups | In use |
| Pre-rotation | Neutral |
| 120 Hz pacing | MIUI holds games at 60 Hz |
| MSAA off | In use |
| Mirror and reflections off | In use; the mirror costs 6.5–7.1 ms in the head camera |
| Remove shader bounds checks | In use |
| Texture mip limit | In use |

## 6. Findings that do not carry over

- **Zero-filling large shader arrays** (3.9 → 15.7 FPS on Adreno 740, claim): DRIG's shaders have no arrays of that size.
- **Console graphics emulation**: draw ordering, tile rasterising in compute, framebuffer feedback and memory readback have no
  counterpart in DRIG.
- **Quarter-rate shading**: little gain and visible damage in the notes.
- **Cheaper HUD or final blit**: the notes show large present costs on Mali, but DRIG measures 0.69 ms for the interface and
  0.29 ms for the upscale.
- **A separate submit thread**: no gain while the GPU is the limit (20.17 → 20.30 updates per second).
- **Decoder, audio and virtual CPU work**: specific to those ports.
- **Desktop presentation fixes** in `qa/`: about Windows swap chains.

## 7. What was read

The scan covered every `.md` and `.txt` file over 1 KB at any depth. It skipped version control, vendored code, build output and
the two private folders that were out of scope.

| Set | Files | Handling |
|---|---|---|
| All files found | 5,797 | 4,580 unique by SHA-1 |
| Outside per-game `local/` folders | 236 | Classified; performance notes read, the rest searched for performance terms |
| Inside `local/` folders | 4,362 unique | Machine-written run logs; 194 are Markdown, searched for performance terms |

- **Read in full:** the Android performance report, the main mobile performance report, the Android GPU survey note, the Android
  port's stage reports, and about 45 desktop performance notes.
- **Searched, with the relevant parts read:** the other survey notes, Windows probe and road-filter notes, plans, release notes and
  issue reports.
- **Duplicates:** three Android documents and one set of tool documents are stored twice; `low-spec.md` is identical in seven games;
  `retroachievements.md` is identical in two groups of three.
- **Nothing useful for speed:** audio, achievements, gamepad and wheel notes; launcher, installer, licence and disc-import notes;
  release checklists; the nine short per-game Android status pages; the next-projects list.
- **Not in the notes at all:** Adreno's depth-rejection hardware, the cost of `discard`, MIUI's 60 Hz rule, isolated link-time or
  profile-guided optimisation, half-precision speed, and image upscalers.
