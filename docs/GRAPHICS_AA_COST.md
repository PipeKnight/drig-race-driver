# Anti-aliasing cost: SMAA against DLAA (row 420)

Row 420 asked why SMAA is slower than DLAA at the same resolution. The [December 19 change](#parallel-finish-and-marking-bounds)
keeps SMAA Ultra and cuts the work on the critical path of the transparent replay.
The [follow-up](#reuse-the-completed-centre-rows-447-and-476) avoids repeating an opaque draw. The December 18
measurements and hypotheses below are the original F1593 baseline. Tags: [O] observation,
[I] interpretation, [H] hypothesis not yet tested.

## Setup

- Machine: RTX 4070, Vulkan, Windows 11.
- Build: grid-app release with `--features dlaa` (DLSS SDK 310.5.3, paths in the machine-local
  `C:\Dev\Reassembly\local\dlaa\desktop-dlaa.json`), main of 18 December 2026 plus
  `crates/grid-app/src/aa_probe.rs`. 1440p stage split and timing: exe 7852DBF8B112. 1080p stage split:
  exe 6DD267D731D6 (clean tree plus aa_probe.rs, after the rebase onto fb035ecdf).
- Scenarios: `settings/race.ini` (Donington) and `settings/race-shibuya.ini`, autopilot race, seed 1001,
  windowed, no vsync, Enhanced look, native render height.
- Variants: [video] `anti_aliasing` smaa (SMAA Ultra, the Enhanced default), taa, dlaa, off;
  `GRID_AA_PROBE=smaa-high|smaa-low|fxaa` on the smaa setting.

## Reproduce

```powershell
# one dlaa build (set DLSS_SDK, VULKAN_SDK, LIBCLANG_PATH first; see docs/GRAPHICS_DLSS_QUALITY.md)
powershell -NoProfile -ExecutionPolicy Bypass -File tools\build_lock.ps1 -HoldMinutes 90 cargo build --release -p grid-app --features dlaa
# copy target\release\grid-app.exe and nvngx_dlss.dll to local\aa-cost\ab.exe and beside it, then:
powershell -NoProfile -ExecutionPolicy Bypass -File tools\build_lock.ps1 -Gpu -Exclusive -HoldMinutes 60 powershell -NoProfile -ExecutionPolicy Bypass -File tools\aa_cost_ab.ps1 -Mode passes -Exe local\aa-cost\ab.exe -Variants smaa,taa,dlaa,off
powershell -NoProfile -ExecutionPolicy Bypass -File tools\build_lock.ps1 -Gpu -Exclusive -HoldMinutes 80 powershell -NoProfile -ExecutionPolicy Bypass -File tools\aa_cost_ab.ps1 -Mode timing -Exe local\aa-cost\ab.exe -Rep 1
py -I tools/aa_cost_summary.py local/aa-cost
```

A run takes about a minute after the first pipeline-cache warm-up; the 28 timing runs of one rep took
about 30 minutes. The Shibuya runs print `fail: no frame_gpu_views line of a 3D view with cascades`
(row 453); their stats are valid.

Evidence (machine-local, not in git): `C:\Dev\Reassembly\local\row420-aa-handoff\` holds the gzipped
`stdout.log` of every run (`r-p~*` stage split, `r-<track>~<res>~<variant>~1` timing, `r-q~*` lane-load
split), `passes-summary.txt`, `timing-summary.txt`, the harness as it ran (`ab.ps1`, `build.ps1`) and the
untested lane-load candidate `lane-load-candidate.patch` (below).

## Per-pass GPU and CPU ms [O]

`GRID_GPU_PASSES=1`, 5-second windows, first window dropped, mean of 5–6 windows. "Top-level sum" adds
every pass without a `/` in its name. The lamp rows sum the `lamp_backing*`, `lamp_stock*` and
`lamp_cover*` spans (encode CPU ms in brackets). A `gpu_pass` value is a mean over the frames in which that
name ran, so these sums are per-frame costs only while each span index runs every frame (true for the
fixed span names here; not for per-frame names).

| Scenario | AA | Top-level GPU | lamp_backing | lamp_stock | lamp_cover | AA pass | main_opaque |
|---|---|---|---|---|---|---|---|
| Donington 1080p | smaa | 9.78 | 1.51 (0.24) | 2.24 (0.35) | 3.72 (0.25) | smaa < 0.2 | 0.67 |
| Donington 1080p | off | 9.92 | 1.53 (0.23) | 2.25 (0.34) | 4.01 (0.21) | — | 0.67 |
| Donington 1080p | taa | 5.08 | 0 | 1.01 (0.33) | 1.48 (0.09) | taa < 0.2 | 0.94 |
| Donington 1080p | dlaa | 3.53 | none | none | none | dlss 0.75 (0.14) | 0.93 |
| Shibuya 1080p | smaa | 8.87 | 1.36 (0.34) | 1.24 (0.50) | 4.26 (0.31) | smaa 0.17 | 0.43 |
| Shibuya 1080p | off | 8.68 | 1.37 (0.34) | 1.23 (0.48) | 4.21 (0.30) | — | 0.43 |
| Shibuya 1080p | taa | 3.55 | 0 | 0.44 (0.40) | 1.06 (0.10) | taa 0.13 | 0.43 |
| Shibuya 1080p | dlaa | 2.73 | none | none | none | dlss 0.77 (0.13) | 0.43 |
| Donington 1440p | smaa | 11.95 | 2.41 (0.22) | 2.86 (0.33) | 3.54 (0.18) | smaa 0.28 | 1.05 |
| Donington 1440p | off | 11.22 | 2.42 (0.23) | 2.79 (0.32) | 3.14 (0.16) | — | 1.05 |
| Donington 1440p | taa | 6.01 | 0 | 1.30 (0.26) | 1.11 (0.06) | taa 0.21 | 1.53 |
| Donington 1440p | dlaa | 5.17 | none | none | none | dlss 1.25 (0.13) | 1.54 |
| Shibuya 1440p | smaa | 15.94 | 2.12 (0.34) | 1.44 (0.50) | 9.69 (0.35) | smaa < 0.3 | 0.58 |
| Shibuya 1440p | off | 15.87 | 2.12 (0.34) | 1.40 (0.49) | 9.93 (0.36) | — | 0.58 |
| Shibuya 1440p | taa | 4.61 | 0 | 0.50 (0.38) | 1.44 (0.09) | taa 0.23 | 0.63 |
| Shibuya 1440p | dlaa | 3.90 | none | none | none | dlss 1.28 (0.13) | 0.63 |

Distinct span names: SMAA and Off 29–57 stock and 29–68 cover spans; TAA 11–16 stock and 10–15 cover
spans. On Shibuya 1440p the SMAA cover spans 56–67 cost about 0.43 ms each. The `lamp_linear_route` log
line reports `windows=32–138` in most frames under SMAA and `windows=0` in every frame under TAA and DLAA.
The 1440p smaa-high, smaa-low and fxaa sums sit beside SMAA Ultra (Donington 11.85–12.03; Shibuya
15.62–16.43), except one Shibuya smaa-high run at 12.86 whose far cover spans did not run: the cover
span count on Shibuya varies from run to run.

## Frame timing [O]

Exclusive gpu lock, 2400 ticks, one rep (reverse-order rep 2 not run), exe 7852DBF8B112.
Medians of the race windows; `gpu_ms`, `r_submit` and `r_encode` are frame_stats fields.

| Scenario | AA | FPS | 1 % low | render_ms | gpu_ms | r_submit | r_encode |
|---|---|---|---|---|---|---|---|
| Donington 1080p | smaa | 62.0 | 50.0 | 15.29 | 7.77 | 6.22 | 3.13 |
| Donington 1080p | smaa-high / smaa-low / fxaa / off | 61.6 / 64.0 / 64.1 / 64.3 | 50.0–52.6 | 14.8–15.7 | 7.65–7.81 | 6.06–6.25 | 2.94–3.12 |
| Donington 1080p | taa | 76.9 | 62.5 | 12.22 | 4.12 | 3.94 | 2.55 |
| Donington 1080p | dlaa | 62.0 | 51.3 | 15.29 | 4.46 | 3.93 | 4.34 |
| Donington 1440p | smaa | 63.4 | 51.3 | 15.37 | 11.21 | 6.12 | 3.01 |
| Donington 1440p | smaa-high / smaa-low / fxaa / off | 63.2 / 62.9 / 63.3 / 63.7 | 50.0–51.3 | 15.3–15.5 | 11.27–11.56 | 5.96–6.15 | 2.96–3.02 |
| Donington 1440p | taa | 75.4 | 62.5 | 12.51 | 5.66 | 4.31 | 2.28 |
| Donington 1440p | dlaa | 62.0 | 50.0 | 15.22 | 6.49 | 4.22 | 4.06 |
| Shibuya 1080p | smaa | 58.4 | 50.0 | 16.52 | 7.75 | 6.96 | 3.27 |
| Shibuya 1080p | smaa-high / smaa-low / fxaa / off | 58.4 / 58.4 / 58.6 / 58.8 | 50.0 | 16.3–16.45 | 7.53–7.72 | 6.95–7.04 | 3.13–3.17 |
| Shibuya 1080p | taa | 72.3 | 57.1 | 13.13 | 3.60 | 4.04 | 3.00 |
| Shibuya 1080p | dlaa | 64.7 | 51.3 | 14.74 | 3.87 | 3.34 | 4.07 |
| Shibuya 1440p | smaa | 58.7 | 50.0 | 16.43 | 11.06 | 7.18 | 3.02 |
| Shibuya 1440p | smaa-high / smaa-low / fxaa / off | 58.7 / 58.9 / 58.7 / 59.0 | 50.0 | 16.2–16.36 | 10.79–11.05 | 7.04–7.17 | 3.01–3.08 |
| Shibuya 1440p | taa | 72.6 | 57.1 | 13.23 | 4.70 | 4.15 | 2.75 |
| Shibuya 1440p | dlaa | 64.9 | 51.3 | 14.92 | 5.37 | 3.71 | 3.67 |

On this machine every cell is limited by the render thread (`render_ms` 15–16.5 ms against `gpu_ms`
4–11 ms). G455's 34.8 FPS SMAA against 75.1 DLAA on Shibuya 1440p was measured on an older build and is not
reproduced here: the gap is now 58.7 against 64.9 FPS.

## What explains the gap

1. **Not SMAA itself [O].** The SMAA pass costs 0.17–0.28 ms GPU. Off costs the same as SMAA Ultra,
   and SMAA High, SMAA Low and FXAA are equal within the run spread, in GPU sum and in FPS.
2. **The non-jittered lamp path [O, cause I].** `crates/grid-app/src/car_reflection_overlay/encoded_lamp_owner.rs`
   runs three parts of the encoded lamp replay only on views without `TemporalJitter` and without
   `DeferredPrepass`:
   - the opaque backing replay (`lamp_backing_opaque`, the gate beside the "Retain the optical cover and
     decal passes" comment);
   - the decal and window spans (`allow_decals`, which reports "decals require non-jittered forward native
     main" when refused);
   - the two-sample cover lanes (depth copy, lane clears, seed, replay, resolve per sampled span, row 447).
   SMAA and Off views have no jitter, so they pay all three; TAA and DLAA views have jitter, so they skip
   them. GPU: backing 1.4–2.4 ms, cover spans 3.5–9.7 ms against 1.1–1.5 ms, stock spans 1.2–2.9 ms against
   0.4–1.3 ms. In total the lamp spans take 6.9–13.2 ms GPU under SMAA against 1.5–2.5 ms under TAA.
   CPU: the lamp pass encode sums are 0.73–1.19 ms against 0.32–0.50 ms, and `r_submit` is
   6.1–7.2 ms against 3.9–4.3 ms.
3. **[H] Most of the CPU gap is submit cost per span, not encode.** The per-pass encode difference is
   0.4–0.7 ms, but `r_submit` differs by 1.8–3.0 ms and `render_ms` by 2.9–3.4 ms. Each sampled span adds
   a depth copy and two to three render passes, so the hypothesis is driver-side cost per pass and per
   copy at submit (row 452 context). Test: count render passes and copies per frame under SMAA and TAA,
   and time `r_submit` with the lanes disabled.
4. **DLAA pays its own CPU cost [O] (row 485).** `r_encode` is 3.7–4.3 ms under DLAA against 2.3–3.0 ms under TAA,
   and DLSS takes 0.75–1.28 ms GPU. On this CPU-bound machine DLAA is no faster than SMAA on Donington
   (62.0 against 62.0–63.4 FPS) and 6 FPS faster on Shibuya.
5. **Open: no lamp span runs under DLAA [O].** Under DLAA not one `lamp_*` span is timed, although
   `lamp_linear_route` still routes the same `covers=` count; under TAA the stock and cover spans run.
   Whether the lamp lenses, covers and windows look the same under TAA, DLAA and SMAA was not checked
   (row 486).

## Original F1593 lane-load candidate (not measured, not landed)

`lane-load-candidate.patch` (evidence folder) lets the lane seed write `code` and `mask` inside the span
rectangle, so the lanes pass loads them instead of clearing the whole target (`GRID_LAMP_LANE_LOAD=0`
restores the clears). It also names each span by type and rectangle share
(`lamp_coverNN_<d|c><l|u>_rNNN`), which splits the per-frame cost into many names. Those names break
the `gpu_pass` sums, because each name is a mean over only the frames in which it ran.
Observations on exe 983DACA2291A:
- Pixel parity is **not** shown. Tick-locked 1080p shots at ticks 1500/1515/1530, lanes loaded against
  lanes cleared, differ in 1 708–7 680 pixels (max channel difference 94–246) on Donington, Shibuya and
  Shibuya night. No same-variant noise baseline was taken, so these may be run-to-run noise or a real
  change.
- Donington 1440p span split: the summed cover-span means fell about 8 % (118.0 to 108.3, inflated by the
  naming above). The Shibuya split and both exclusive timing reps did not run: they timed out in the
  build-lock queue.

## Following the actual render path (row 420, 19 December)

The absence of `lamp_*` under DLAA is decided **before** the delegate's jitter check. Bevy 0.19.1
`bevy_anti_alias/src/dlss/prepare.rs` inserts `MainPassResolutionOverride(render_resolution)` even at
1:1. The vendored `main_transparent_pass_3d_node.rs` requires **no** override to call the delegate.
With `oit=false override=true viewport=None` the node renders the ordinary sorted transparent phase
with the override viewport. Routing a cover material does not imply that it went through RGB10A2.
This accounts for the F1593 DLAA trace. Glazing also has its own native path (`native_glazing.rs`).

On the Enhanced forward path, `car_surfaces.rs` requests source windows only for SMAA and Off
with the window pilot off. TAA can enter the delegate. Its jitter excludes the independent opaque
replay and `allow_decals`; it does **not** exclude a non-decal two-sample cover seeded from the
scene. In `encoded_lamp_owner.rs`, `sampled` requires backing for decals only. A change that simply
diverts SMAA to the DLAA or TAA path would change which materials and depth samples are drawn.

In the existing replay a ready backing costs three initial passes (clear optical history, opaque
reference, opaque pair). Each stock span has one main pass and two additional passes if it includes
backing paint. A centre-only cover has two passes. With backing, a sampled lens has four (lanes,
centre depth, resolve, record writes); a sampled decal has three (no centre depth). Each sampled
span copies depth once. The historical masks count even zero-alpha depth writes: `merge_samples`
discards below 0.5 but `record_lens_writes` accepts any positive mask. Fusing those operations
with the same discard would lose history.

## Parallel finish and marking bounds

1. Split the main view's shared encoder just before and after the independent opaque replay. The
   worker pool can finish the earlier camera commands, the opaque replay and the subsequent spans
   in parallel. `ViewEncoder::end` queues the same commands in the same order, including any
   finished buffers added by other systems. There is no new GPU queue submit. The split requires a
   shared view, parallel finish, an open encoder and a prepared backing. `GRID_LAMP_SPLIT=0` disables it.
2. The world box of a long diagonal or near-plane-crossing road marking can project across most
   of the screen. After the span order, small-object policy and batch membership are fixed, use
   the current decal triangles to bound seed, resolve and optical history transfers. Apply the same
   mesh transform as `track_surface_basis.wgsl`, clip edges to `0 <= z <= w` before dividing, then
   pad by two pixels (including the translated sample viewport). Use the intersection with the
   existing rectangle and propagate it to the backing union. Missing geometry in **any** batch
   member, unreadable indices, unsupported topology, nonfinite projection, empty result or exceeding
   the original 16,384-triangle extraction budget keeps the previous bounds
   ([row 476](#separating-projection-and-geometry-limits-row-476) raises it to 32,768).
   `GRID_LAMP_MARKING_BOUNDS=0`
   disables it. Neither change alters the pass or depth-copy count for a given plan.

### Measurements, December 19 [O]

One release `grid-app --features dlaa` on `4bc2c7a3e` plus this change, SHA-256
`F592A4C0609662D1B9C94560971AFFE35A3E74047D5DE225CF1B2FE5C846D363`. Same machine, settings and
seed as above. `local/aa420a/{build.ps1,check.ps1,run.py,review.py}` and `runs/*/{command.json,stdout.log,exit.json,checked.json}`
hold the local commands and evidence. A = both switches 0, B = defaults. Exclusive GPU and build
locks, 2,400 ticks per window, 32 runs including controls. At 1440p the order was A / split only /
bounds only / B, then the reverse on repetition two; at 1080p A / B and B / A. DLAA ran after
each group. Drop the first two driving windows after warm-up/race start; 1,183 one-second windows
left, none unfocused. Mean of the two runs' mean reported FPS, 1% lows (inverse p99 histogram
bucket) and median stage times in ms. The two reps drifted, so compare paired changes.

| Scene | SMAA FPS A → B | Change | DLAA FPS | SMAA 1% low | render_ms | gpu_ms | r_submit | r_encode |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| Donington 1080p | 63.91 → 73.17 | +14.5% | 62.66 | 52.63 → 58.82 | 14.76 → 12.72 | 8.07 → 7.83 | 6.05 → 4.29 | 2.94 → 2.94 |
| Donington 1440p | 58.94 → 64.16 | +8.9% | 58.43 | 50.00 → 52.03 | 16.05 → 14.37 | 12.61 → 12.14 | 6.22 → 4.43 | 3.11 → 3.29 |
| Shibuya 1080p | 58.25 → 67.02 | +15.1% | 65.13 | 50.00 → 52.78 | 16.27 → 14.07 | 7.99 → 7.81 | 7.09 → 4.47 | 2.98 → 3.43 |
| Shibuya 1440p | 54.61 → 63.67 | +16.6% | 62.79 | 45.00 → 51.32 | 17.34 → 14.59 | 12.12 → 11.47 | 7.45 → 4.50 | 3.06 → 3.52 |

- B gained 4.91–10.65 FPS in all eight pairs. On Shibuya 1440p the runs were 50.86 → 60.86
  and 58.35 → 66.49. The gap to DLAA is now within the run spread there. DLAA still costs
  much less GPU time (5.84 vs 11.47 ms); the CPU result is not a prediction for slower GPUs.
- Split alone raised median camera command buffer counts by two (8 → 10 and 9 → 11).
  `r_submit` fell 1.65–1.96 ms on Donington and 2.66–2.93 ms on Shibuya. FPS rose in each of
  the four split-only pairs. [I] This supports the longest encoder finish as the principal CPU
  bottleneck; it does not isolate a driver cost per pass or per copy.
- Bounds alone saved 0.29–0.43 ms `gpu_ms` in the four 1440p pairs. Its FPS effect alone was
  mixed (−0.75 to +3.20). The last cumulative `backing_full / backing_frames` share averaged
  46% → 4% and 91% → 62%. The `unboxed` diagnostic covers the whole transparent phase, so
  sky or smoke in that list is not proof of a sampled cover. Large **boxed** markings contribute.
- Four separate 1440p `GRID_GPU_PASSES=1` runs (2,000 ticks, five retained 5 s windows per
  run, GPU lock only): `lamp_backing_opaque` 2.832 → 2.375 and 2.241 → 2.105 ms; `smaa`
  0.339 → 0.340 and 0.308 → 0.329 ms. These fixed-name observations are secondary to the
  exclusive whole-frame timings; no sum of intermittent span averages is used.

### Window checks [O]

`local/aa420a/runs/shot~*`: 21 Enhanced windows at 1920×1080, 126 PNGs at ticks
240/390/800/1500/1515/1530. `GRID_TICK_INTERPOLATION=0`, `GRID_MAX_TICKS_PER_FRAME=1`,
`GRID_REFL_NEAR_PER_FRAME=0`, `GRID_REFL_FAR_EVERY=0`. A/B/B/A on Donington, Shibuya and
Shibuya with `GRID_NIGHT_LIGHTS=force`. Same executable, settings and simulation tick, no image
amplification. `before-after.png` shows tick 1500; `detail.png` shows the cars at 1:1.

- No visible loss of lamps, panes, road markings or reflections in the SMAA pairs. This is
  not bitwise parity. In `images.json`, over the 18 frames, A/A and B/B had 190,478 and
  98,252 pixels with a channel difference above 16; the four cross-arm totals were
  102,723–195,293. Large early differences include animated sky beams changing position
  even across repeated runs of one arm (`night-outlier.png`, `night4.jpg`, row 477).
  In the car region `[662,1258) × [567,996)` no frame had more than 22 pixels where both
  samples of one arm were above both samples of the other by over 16 in a channel.
- `modes.png` shows the same car at 240 and 1500 on Donington and forced-night Shibuya.
  The rear lamps are present under SMAA, TAA and DLAA. The rear window is visibly darker
  under SMAA; the cage shows through and the REMUS lettering is dimmer. This is an existing
  cross-mode difference (row 486), not an A/B change. All four DLSS presets ran on Shibuya
  with their requested reconstruction active. Off also used the optimized replay.
- Two further SMAA windows exercised `GRID_BEVY_PARALLEL_FINISH=0` and
  `GRID_BEVY_VIEW_ENCODER=0` separately. Neither split the view. The GPU history test
  `tests/view_encoder.rs` checks ordering with deferred splits between ordinary systems and
  prefinished buffers, as well as an empty split and the nonshared path.

## Follow-up: temporary attachments and later readers (row 447, experiment only)

The control for this experiment is **after** the F1604 encoder split and marking bounds.
The same binary selects two independent changes. Neither touches the order of the main
transparent draws, the two-sample viewport offset or the centre depth copy.

- **Local seed.** The seed runs over the same rectangle as the resolve, before the lane
  geometry. The reference clears both attachments and then seeds RGB10A2. The candidate
  loads them, overwrites both colour samples and initializes their R8 mask to zero in
  the seed. The depth test is `Always`. Geometry may never rely on the loaded values:
  everything that can reach the resolve or optical history is inside the initialized
  rectangle. This also applies to the simple, no-backing two-sample seed used by TAA.
  The single-sample pass and two-sample depth still clear as before.
- **Backing lifetime.** Only a paired seed reads the private reference, pair and prior-write
  mask. Traverse the spans backwards to bound the union of **later** reads. An unknown
  sampled rectangle forces a full read; a centre-only cover does not read the backing.
  Prior writes matter only in the intersection of this span and those later reads,
  even for zero-alpha depth writes. No paint or history is needed after the last read.
  Paint in the prefix can follow the opaque draws in the same pair of passes. Between
  reads, the only operations on either private colour/depth layer are paint draws, so
  they can share one pass per layer in the original order. This does not move the
  paint in the main view. The complete original pipeline eligibility check still runs.

The diagnostic patch is retained under `local/aa447a/experiment.patch` (base `b83b3a6d6`,
executable `10C12BD7C778`). Four 1440p runs, counting actual operations in blocks of 300
backed frames: total replay passes per frame fell from 47.16 to 42.29 on Donington and
81.85 to 78.17 on Shibuya. Separate paint passes fell from two to zero, history passes from
7.28 to 4.44 and 13.35 to 11.66. The body finish still draws in both initial layers.
**No reliable timing win established.** The first matrix suffered severe external variability
and a minimized window (0×0), and a retry lost focus. The isolated changes did not give a
consistent gain in the remaining controls. Both variants were removed before testing the
shared centre below. Do not treat the number of passes removed as a time saving.

## Reuse the completed centre (rows 447 and 476)

The spectator coverage pass already draws the opaque and alpha-tested batches at the
unshifted pixel centre. Its two resolve draws finish reading that private colour/depth
pair before the lamp replay. The latter used to draw the same batches at the same centre
again, restricted to the backing union. The earlier draw covers the entire union. Hand
its attachments to the lamp pass instead of redrawing the centre or copying the textures.

The two consumers do **not** agree on alpha. The first uses it to mark owners and
clears to transparent black. The second originally cleared to opaque black, but
`seed_opaque_backing` tests only RGB and depth against the current scene. Sharing is
allowed only when the opaque, cutout and paint blends cannot use destination alpha
for RGB, and when fragments with changed output alpha cannot use it to blend RGB.
Both passes already reject alpha-to-coverage. The 2× replays at first stayed independent
because their spectator cards use different coverage shaders; row 412 later shares them
too ([below](#reuse-the-crowd-pair-row-412)). Paint updates **both** layers at the original stock
boundaries. The history reset, depth copies, sample clears, resolve and order of all
main-view draws stay in place.

`crowd_pairs.rs` publishes the centre after both resolves. The hand-off is single-use,
keyed by extracted frame, view entity, main colour and depth texture IDs, with a size
check. The next producer clears both attachments. If the producer is disabled, not ready,
incompatible or absent, the lamp replay allocates its old private centre on demand.
`GRID_LAMP_CENTRE=0` forces that control. `GRID_LAMP_CENTRE=ab` alternates eligibility
by extracted frame; only that diagnostic mode gives the shared path a separate timer.

### Isolated opaque replay

Base `6176acbd1`, `local/aa447b/`, release `5C3A5D801154`, RTX 4070/Vulkan. Both arms
include F1604. Four ordinary SMAA windows under the exclusive lock, 2,000 ticks each,
`GRID_GPU_PASSES=1`, 5 s reports. Discard the first report after warm-up; compare
`lamp_backing_opaque` and `lamp_backing_shared` **within** each remaining report.
These are mutually exclusive samples of the same block, not additive frame costs.

| Scene | GPU ms private → shared | CPU ms encoding the block | Faster GPU reports |
|---|---:|---:|---:|
| Donington 1080p | 2.183 → 1.065 | 0.378 → 0.214 | 6/6 |
| Donington 1440p | 3.622 → 1.932 | 0.364 → 0.211 | 6/6 |
| Shibuya 1080p | 1.794 → 0.979 | 0.609 → 0.352 | 6/6 |
| Shibuya 1440p | 2.995 → 1.651 | 0.585 → 0.357 | 6/6 |

### Whole-frame and image checks

The project locks exclude competing builds and participating captures, not unrelated
applications. A separate GPU workload overlapped the alternating profiles and first
whole-frame series. Treat the block times above as **paired under load**, not idle costs.
In `perf.log` (16 ordinary windows, both orders, 579 focused intervals) the whole-frame
GPU median improved in all eight pairs. The average saving was 0.75/1.53 ms on Donington
and 1.30/1.84 ms on Shibuya at 1080p/1440p. FPS improved in only five pairs. Do not
compare these absolute rates to the earlier F1604 runs.
The second series (`perf2.log`) overlapped a different load after waiting in the
queue. Six of eight pairs failed the focus or interval-count checks. Exclude that
entire series rather than selecting its two better 1440p results.

The next attempt (`perf3.log`) stopped when the second window lacked focus. The
final series (`idle.log`, `idle.json`, independently checked in `audit.json`) used
fresh runs with a pre-launch load check and bounded focus retries. GPU utilization
before launch was 3–24%, memory in use 1,642–2,194 MiB. Two runs lost focus and
were replaced. Both orders, 16 accepted 2,400-tick runs, 580 focused one-second
intervals after dropping the first two driving intervals per run. Same settings and
aggregation as F1604. A is the private centre, B the default shared centre.

| Scene | GPU ms A → B | Main view transparent ms | FPS | 1% low | render_ms | r_submit | r_encode |
|---|---:|---:|---:|---:|---:|---:|---:|
| Donington 1080p | 8.040 → 7.723 | 4.775 → 4.328 | 38.55 → 40.13 | 35.02 → 30.03 | 24.60 → 23.07 | 6.86 → 6.68 | 6.34 → 5.85 |
| Donington 1440p | 12.122 → 11.297 | 7.884 → 6.723 | 39.73 → 41.44 | 25.02 → 35.02 | 24.42 → 23.48 | 7.17 → 7.14 | 5.83 → 5.46 |
| Shibuya 1080p | 7.867 → 7.457 | 4.759 → 4.394 | 41.49 → 40.68 | 30.00 → 35.02 | 23.75 → 23.55 | 6.44 → 6.41 | 6.52 → 6.46 |
| Shibuya 1440p | 11.457 → 10.828 | 7.422 → 6.612 | 42.80 → 43.93 | 30.00 → 35.02 | 22.89 → 23.37 | 6.65 → 7.04 | 5.60 → 5.83 |

All eight pairs had lower whole-frame GPU medians (0.020–0.930 ms saved).
Equal-weight mean: 9.872 → 9.326 ms, down 5.5%. The transparent column averages
the main camera's `g_transp` reports, not overlapping per-pass timers. The render
thread remained much slower than the GPU. Its time and FPS each improved in only
four pairs. Even the private Donington 1440p control went from 30.45 to 49.01 FPS
between orders. Keep the GPU saving; do not infer a repeatable FPS gain from the
40.64 → 41.54 mean or compare rates across different machine loads.

`images.log`: 21 Enhanced + Type2 capture windows and three fallback checks. Same
1,560-tick A/B/B/A protocol as F1604, 18 matched SMAA positions across Donington,
Shibuya and forced-night Shibuya. `before-after.png`, `detail.png`, `road.png`:
no visible A/B change in glass, tail lamps, bodywork, markings or road reflections.
These are not pixel-identical captures. At a channel difference above 16, repeat
totals were 124,818 and 55,218 pixels; cross-arm totals ranged from 46,665 to
141,460. At each pixel and channel, compare the two ranges spanned by the repeats.
At a gap above 16 there were 26,722 pixels across all positions, only 11 in the
central car crop and 16 in the overlapping lower road crop. The largest outlier,
Shibuya tick 800, is concentrated in the sky around the moving beams (`shi-800.jpg`).

Off used the shared centre. TAA and DLAA ran on Donington and forced-night Shibuya.
All four requested DLSS modes were active on Shibuya. Disabling parallel finish
or the shared view encoder separately still allowed centre reuse. Disabling the
producer (`GRID_PERF_TEST=no_crowd_pairs`) retained the independent lamp replay
and encoder split without a shared-centre marker.

### Reading the remaining full-target count (row 476)

With merge, scissor and backing scissor enabled, `backing_full` counts a successful
backing with `backing_rect == None`. The backing requires `has_lanes`, so there is
at least one sampled span. `transfer_rect` returns `None` for an empty or full clipped
union **inside a span**. `backing_rect` propagates that `None` immediately. In contrast,
several partial spans that together reach all four screen edges give `Some(full)`,
which does not increment the counter even though the scissor covers the viewport.
Thus the 62% on Shibuya cannot be explained by combining separate partial spans.
It is a lower bound on full-area work, not an attribution to a specific mesh.
Inspect the retained batches of sampled spans after `Markings::tighten`; an incomplete
mesh set or empty tighter result conservatively retains the original rectangle.

### Retained sampled batches after tightening (row 476)

The F1619 diagnostic inspects **only** sampled spans after tightening and
successful opaque replay. For each unclipped span, walk the actual retained
leader and follower ranges, check their count against the original batch
rectangles, and project the available marking triangles per draw. A successful
tightening leaves one partial rectangle; a remaining full or empty span
therefore still has its original batch rectangles. Do not query `Bounds::rect`
again: that would increment the live fallback counters.

| SMAA scene | Frames | `None` | `Some(full)` | Smaller rect | Mean backing area | Sampled transfers |
|---|---:|---:|---:|---:|---:|---:|
| Donington 1080p | 2,402 | 71 | 19 | 2,312 | 45.5% | 0.378 |
| Donington 1440p | 2,154 | 69 | 18 | 2,067 | 45.0% | 0.378 |
| Shibuya 1080p | 2,224 | 1,224 | 122 | 878 | 84.5% | 1.779 |
| Shibuya 1440p | 1,938 | 1,037 | 110 | 791 | 83.9% | 1.757 |

Last column: sum of per-span transfer rectangles in screen areas per frame,
before MSAA. These are geometric footprints, not measured bandwidth or time.
All 8,718 driving records decoded. Each run used 2,400 ticks. Frame counts
differ with machine load. The diagnostic is unsuitable for FPS comparisons.

On Shibuya at 1440p, 462 frames had a full decal span with boxes but
incomplete triangle data, 438 had at least one full projected decal draw
in a complete span, 96 had a decal missing a box, 52 had an unboxed lens
and 48 had a full union of smaller decal projections. Categories can
overlap. The corresponding 1080p counts were 637, 460, 100, 52 and 49.
All 685 boxed draws with missing triangle data at 1440p and all 935 at
1080p belonged to entities with valid triangles elsewhere in the same
run. This suggests checking the per-frame geometry budget. It does not
prove that every miss is caused by that budget.

Even replacing **all** transfers in the incomplete and full-draw categories
with empty rectangles could save at most 12.3 percentage points of mean
backing area at 1440p (12.7 at 1080p) on Shibuya. Recompute the union with
all unaffected spans still present. The corresponding ceiling for summed
transfer area is 0.524 screens per frame at 1440p. On Donington the same
categories account for at most 0.2 percentage points of backing area.
The next experiment measures budget refusals and excludes triangles entirely
outside the padded viewport before clamping projections to its edges. It
keeps the same geometry, span membership, sample count and draw order.

Local evidence: `local/aa476a/experiment.patch`, `trace.py`, `results.json`,
`limits.py`, `limits.json` and `runs/*/stdout.log`.

### Separating projection and geometry limits (row 476)

The old projection clamped both extrema of each triangle to the screen
**before** adding a two-pixel margin. A triangle wholly to the left therefore
contributed a strip at the left edge. A long marking with triangles on
opposite sides could produce a screen-wide union. Test the padded projection
for separation first, retaining the existing near/far clipping, margin and
empty-span fallback. Independently test a larger but still bounded per-frame
triangle budget. Neither change culls geometry from the actual draw.

`local/aa476b/probe.log` and `results.json`: ten SMAA windows, 29,672
driving reports from `lamp_lane_areas` (one per replay). **At cap** =
frames that refused at least one extraction for lack of budget. **Full**
= frames with at least one full-target sampled transfer. **Screens** =
mean summed sampled transfer area per frame, in units of one viewport.

| Scene | Budget | Reject offscreen before clamp | At cap | Full | Screens |
|---|---:|:---:|---:|---:|---:|
| Shibuya 1440p | 16,384 | No | 36.49% | 54.33% | 1.742 |
| Shibuya 1440p | 32,768 | No | 0% | 34.94% | 1.629 |
| Shibuya 1440p | 16,384 | Yes | 34.95% | 33.30% | 1.064 |
| Shibuya 1440p | 32,768 | Yes | 0% | 7.03% | 0.828 |
| Shibuya 1080p | 16,384 | No | 35.31% | 53.74% | 1.751 |
| Shibuya 1080p | 32,768 | Yes | 0% | 7.42% | 0.839 |
| Donington 1440p | 16,384 | No | 0% | 2.49% | 0.372 |
| Donington 1440p | 32,768 | Yes | 0% | 2.18% | 0.202 |
| Donington 1080p | 16,384 | No | 0% | 2.44% | 0.404 |
| Donington 1080p | 32,768 | Yes | 0% | 2.14% | 0.207 |

Shibuya reached 21,647 extracted triangles; Donington peaked at 1,751.
The cap explains many missing spans, while pre-clamp rejection also helps
when the cap is never reached. It shrinks some already-partial transfers,
which were excluded from the preceding full-span ceilings. The figures
do not measure the cost of projecting more triangles or the time saved
by touching fewer pixels.

### Transfer timing without area tracing (row 476)

`local/aa476b/timing.log`, `verification.json`: 16 focused SMAA windows.
Use variants 0 and 3 of the same executable without per-frame area logging.
Compare by [race tick and load](#measuring-coverage-cost-on-a-busy-machine).
Values are median paired differences in ms, original minus candidate; a
positive number means less time. `g_transp` includes the optical replay;
the GPU span includes unlabelled gaps.

| Scene and order | Matched seconds | Lower `g_transp` | `g_transp` | Other marked GPU | GPU span | `r_encode` | Frame |
|---|---:|---:|---:|---:|---:|---:|---:|
| Shibuya AB | 22 | 19 | 1.290 | 0.070 | 1.715 | 0.010 | 1.635 |
| Shibuya BA | 21 | 19 | 0.620 | −0.010 | 0.610 | −0.090 | 0.130 |
| Donington AB | 10 | 4 | −0.025 | −0.015 | −0.035 | −0.025 | −0.520 |
| Donington BA | 34 | 24 | 0.080 | 0.020 | 0.140 | 0.020 | 0.120 |

Shibuya: 43/147 eligible seconds, median `g_transp` saving 0.680 ms
(0.590 at 1080p, 0.930 at 1440p). Halving all three load tolerances
retained 23 seconds and the same median. All 22 AB matches had at least
10% external 3D load on both sides; all 21 BA matches had less than 10%.
Order and GPU load are confounded. Donington: 44/146, median saving
0.030 ms, inconsistent across orders. Only four matches had CPU load
at or above four on both sides, all on Donington. These are intervals
inside eight pairs, not independent trials or a general FPS estimate.

The repeat adds two orders on Donington at both sizes and Shibuya at
1080p. All six repeat pairs had lower median `g_transp` and GPU span,
but only three had lower median frame time. Pooling **both series** by
matched second, with the same tick and load criteria:

| Scene | Pairs | Seconds | Lower `g_transp` | `g_transp` saved | GPU span saved | Frame saved |
|---|---:|---:|---:|---:|---:|---:|
| Shibuya 1080p | 4 | 29 | 28 | 0.560 | 0.560 | 0.170 |
| Shibuya 1440p | 2 | 29 | 24 | 0.930 | 0.930 | 0.760 |
| Donington 1080p | 4 | 54 | 37 | 0.040 | 0.060 | 0.045 |
| Donington 1440p | 4 | 49 | 35 | 0.140 | 0.170 | −0.030 |

Across 28 windows (161/513 eligible seconds), Shibuya saved a median
0.670 ms in transparency and 0.640 ms over the GPU span. Every pair
improved on both measures; four of six also improved median frame time.
The transparency saving held in both orders (AB 0.790 ms, BA 0.560 ms),
with both external GPU loads ≥10% (26/29 faster, median 0.790 ms)
and both <10% (26/29, 0.450 ms). The latter now includes both orders;
all 29 busy matches were AB, so the gap cannot be attributed to load.
Donington saved 0.070 ms in transparency but frame time was flat
(−0.010 ms saved). Of 13 busy GPU matches there only four showed a
transparency saving. Median combined extraction and encoding cost rose
0.010 ms on Shibuya and 0.030 ms on Donington. CPU load groups (both
≥4 / both <4 / crossing): Shibuya 3/50/5, Donington 11/81/11.
The case for the change is GPU headroom on long markings. These data
do not establish a uniform throughput gain.

Evidence: `local/aa476b/validation.log`, `validation/verification.json`,
`verification-all.json`, `matched-report.json` and `local/aaSubmit2/matched_report.py`.

### Transfer image checks (row 476)

18 interactive windows, 108 images at ticks 240, 390, 800, 1500, 1515
and 1530. Use ABBA for Donington and Shibuya SMAA, forced-night Shibuya
SMAA and Shibuya Off, plus AB for Donington TAA. All logged the requested
variant. For each of the 30 scene/tick combinations also compare against
the corresponding F1619 default capture. The unamplified panels show no
visible change to markings, car edges or lamps. The largest repeat-separated
difference was at Shibuya tick 240, in the upper half with moving light
beams. For each channel, compare the non-overlapping part of the two
repeat ranges. At most 26 pixels in the lower half exceeded 16 levels in
any channel (Donington tick 800); none exceeded 64. Use this to locate
possible issues, not as a requirement for pixel identity.

Evidence: `local/aa476b/visual.log`, `scene-check.json`, `comparison-ru.png`
and `sky-check.png`. The TAA pair has no repeat control.

## Reuse the crowd pair (row 412)

The crowd coverage pass also draws every opaque and alpha-tested batch into a two-sample
layer one texel larger than the target, with the same half-pixel viewport offset, format,
depth clear and stripped integer-phase defines as the lamp replay's own two-sample layer.
`crowd_pairs::take_pair` now hands that layer on once per frame, under the same key and
blend conditions as the centre, and the lamp replay skips its own initial two-sample draw.
Paint at the stock boundaries still updates both layers. The spectator cards are the one
difference: the crowd layer carries their two-lane coverage from the card alpha (the lanes
the crowd resolve already gives the main image), the old lamp layer their alpha-tested
centre coverage. `seed_opaque_backing` compares RGB and depth only, so the private owner
alpha does not matter. Without the crowd pass the lamp allocates its private layer on
demand; `GRID_LAMP_PAIR=0` forces that control.

On the rented server (RTX 4000 SFF Ada, 1080p SMAA, two ABBA pairs) GPU time fell
0.9–1.4 ms a frame on Donington, Shibuya and Milan and fps rose about 8 %; matched
tick-1500 shots differ less than two runs of the same arm (F1754).

## Scissor the crowd replay (row 632)

The crowd coverage pass resolves the two lanes only where one of them holds a spectator,
but its 1x and 2x replays drew every opaque and alpha-tested batch over the whole target.
`crowd_pairs::crowd_area` (main world, after visibility) now projects the bounds of every
visible spectator on the camera's layers (skinned near bodies: a 4 m cube around their
origin; a part crossing the camera plane or without bounds: the whole target) and the
render world scissors the resolve and merge draws to that rectangle plus 8 px.

The two replayed layers are also what the lamp replay reuses (F1611, row 412), and the
lamp needs its own rectangle, which is usually larger and computed only later in the frame.
A scissor to the spectators alone therefore saved nothing: the lamp refused the layers in
every frame on Donington and drew its own again (`lamp_backing_opaque` 0.01 -> 1.39 ms).
The layers are now drawn over the spectators' rectangle joined with the rectangle the lamp
asked for in the previous frame, widened by 32 px. `take_centre`/`take_pair` take the
consumer's rectangle and hand a layer on only when the replay drew all of it; otherwise the
lamp draws its own layers as before, so a fast camera turn costs time, never a wrong pixel.
`crowd_scissor` lines (every 600 frames) print the spectator and layer shares and how often
the lamp took or refused the layers. `GRID_CROWD_SCISSOR=0` draws the whole target,
`GRID_CROWD_SCISSOR=spectators` the spectators' rectangle only (measurement switches).

Rented server (RTX 4000 SFF Ada, 1080p windowed Enhanced SMAA, two ABBA pairs, one exe,
on against `GRID_CROWD_SCISSOR=0`), GPU ms and fps:

| Track | layer share | lamp refused | GPU ms off -> on | fps off -> on |
|---|---|---|---|---|
| Donington | 0.60 | 4 / 1200 | 9.37 -> 8.62 | 96.4 -> 101.6 |
| Le Mans | 0.48-0.53 | 120 / 1200 | 10.61 -> 9.85 | 83.1 -> 87.7 |
| Shibuya | 0.96 | 38 / 1200 | 9.24 -> 9.08 | 95.3 -> 96.9 |
| Milan | 0.91 | 14 / 1200 | 11.92 -> 11.96 | 75.7 -> 75.5 |

On the owner's RTX 4070 (Le Mans, two reps) GPU time fell 7.60 -> 7.24 ms at 1080p and
11.30 -> 10.93 ms at 1440p; fps did not change there, because the render thread sets the frame.
The repeat after the v0.1.4 gate (same exe, 1800 ticks, two reps ABBA, no other GPU load,
F1779) gave, off -> on:

| PC, RTX 4070 | GPU ms 1080p | GPU ms 1440p | fps 1440p |
|---|---|---|---|
| Donington | 6.13 -> 5.72 | 9.31 -> 8.61 | 96.5 -> 100.3 |
| Shibuya | 6.00 -> 5.88 | 8.98 -> 8.79 | 96.0 -> 95.7 |

On Donington the layers cover 46 % of the target and 1440p crosses 100 fps; on Shibuya they
cover about 97 % and the change is within noise, as on the server.

Tick-1500 window shots differ only in the fps overlay on Donington and as much as two runs of
the same arm elsewhere. Milan and Shibuya keep spectators on both sides of the road, so their
rectangle covers nearly the whole target; a tighter bound would need one rectangle per side.

## Draw the scene again only where it is read (row 805)

A census of fragment shader invocations (Vulkan pipeline statistics, 2560x1440 Enhanced SMAA,
RTX 4000 SFF Ada) showed what the crowd pass spent: not the empty corners of the cards, but two
more drawings of the whole opaque scene, at one and at two samples, plus two resolves. The resolve
reads only pixels that a spectator touches, the lamp replay only its own rectangles.
`crowd_pairs.rs` now works in this order:

1. The centre is a copy of the main image and depth, made only when the lamp replay used the
   layers in the last frame.
2. The spectators alone (`BinnedRenderPhase::render_where`) mark the pixels they own at one sample
   and the lanes they cover at two. The lamp replay's rectangles of the last frame, 32 px wider,
   are marked too.
3. A fullscreen draw writes the near depth on every unmarked pixel of the two-sample layer.
   The prepass batches then put the scene's depth on the marked ones (without the spectators,
   whose lanes come from their own coverage), so hidden surfaces are not shaded either.
4. The opaque and cutout batches fill the two-sample layer; early depth rejects the rest.
5. One resolve writes the main image directly.

`take_pair` takes a list of rectangles instead of their union: the lamp replay passes one for each
cover span, one pixel wider for the lanes' half-pixel offset. A span without a rectangle asks for
the whole target, and a rectangle outside last frame's is refused as before (row 632).

Two things that did not work: marking the lamps' area by drawing the far depth over the near one
made the replay shade more than before (Milan 12.3 M fragments against 8.8 M). [I] The GPU loses
its coarse depth rejection when depth is written in both directions. And one union rectangle for
the lamps kept most of the screen open.

| Fragments a frame, M | 1x replay | 2x replay before | 2x replay now |
|---|---|---|---|
| Milan | 8.2 | 8.8 | 3.2 |
| Demolition derby | 7.2 | 7.8 | 3.4 |
| Shibuya | 6.5 | 7.1 | 2.5 |

The new layer also needs a depth-only draw (3.5-4 M fragments without shading) and the marks
(2-3.8 M fragments of an R8 mask). One race window per scene; the runs do not cover exactly the
same moments.

GPU ms on the helper machine, which was busy, so whole-frame times scatter by 1-2 ms. `g_transp`
is the crowd pass with the lamp passes:

| 2560x1440 Enhanced SMAA | `g_transp` before | after | runs of each |
|---|---|---|---|
| Milan | 12.5 | 9.5 | 1 (another program disturbed the second pair) |
| Demolition derby | 9.7 (9.4-10.1) | 7.2 (7.1-7.4) | 2 |
| Shibuya | 10.7 (10.4-10.9) | 9.6 (8.7-10.5) | 2 |

On the owner's PC (RTX 4070, driver 621.47, no other load, 1,400 ticks a run, two runs of each in
the order old, new, new, old; 2560x1440 Enhanced SMAA, native, no vsync), the commit before against
the commit with the new order. Mean of the driving windows, GPU ranges of old and new never overlap:

| Track | GPU ms before | after | `g_transp` before | after | fps before | after |
|---|---|---|---|---|---|---|
| Milan | 10.32 | 7.82 | 6.02 | 3.53 | 85.8 | 88.4 |
| Demolition derby | 9.59 | 7.27 | 5.57 | 3.23 | 96.3 | 111.7 |
| Shibuya | 8.34 | 6.38 | 4.78 | 2.84 | 94.4 | 97.9 |

The render thread needs 8-10 ms a frame there, so it sets the frame rate and little of the GPU
time shows in fps; Milan's fps ranges overlap (82.7-88.9 before, 84.2-92.5 after). This answers
row 654 as well: with spectators on both sides of the road the pixels are marked one by one, so a
rectangle for each side is no longer needed.

`GRID_CROWD_DEPTH=ab` runs the depth step in every other frame of one race, which cancels the
load. Depth and colour draw together, without and with it: Milan 3.74 -> 3.15 ms, derby
2.37 -> 1.90 ms, Shibuya 3.72 -> 3.37 ms; the render thread spends up to 0.2 ms more on encoding.
`GRID_CROWD_DEPTH=0` leaves the step out and `=opaque` limits it to opaque batches.

Pictures: 38 matched frames each of Milan, the derby and Shibuya at 1080p, and 39 from the first
ticks of Milan, equal the old executable's, except for the key hint strip (it follows the wall
clock) and one Milan frame with 119 pixels, which two runs of the old executable show as well.

## Checking the apparent CPU slowdown (Q62)

The F1611 private-centre control already had much higher CPU times than F1604.
Compare the same settings, not the two defaults: the later run used
`GRID_LAMP_CENTRE=0`. Both include the encoder split and marking bounds.
On the four 1080p repeats per build, the mean of per-run medians changed as follows:

| Historical control | Main ms | Fixed ms/tick¹ | Bind ms | Encode ms | Submit ms | Render ms | GPU ms | Process CPU-ms/frame² |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| F1604 | 6.95 | 1.55 | 1.80 | 3.18 | 4.38 | 13.40 | 7.82 | 42.2 |
| F1611, private | 14.84 | 2.65 | 3.45 | 6.43 | 6.65 | 24.17 | 7.95 | 81.2 |

1. Approximate, `fixed_ms × fps / sim_ticks_per_s` within each driving interval.
   The main schedule includes the fixed loop. Main and render overlap.
2. `1000 × cpu_load / fps`, summed over all process threads, **not** frame latency.
   On Windows `frame_split.rs` obtains the process kernel and user times from
   `GetProcessTimes`. This does not measure other applications or core frequency.

The mean median transparent draw count was 163.1 vs 163.6. A change to one render
pass does not explain why fixed simulation, main and several render stages all
became slower. The historical comparison alone cannot isolate a source change.

### Matched protocol

Use the frozen F1604 and F1611 binaries, not a reconstruction from a later main.
On each track use A/B/C and C/B/A. A is F1604, B is F1611 with reuse disabled,
C is F1611 default. A receives the same environment as B and predates the switch.
Use Enhanced, 1080p native SMAA, 2,400 ticks and the same focus and warm-up rules.
The project GPU and all build slots are reserved. At the application's frame
reports, read system busy time (`GetSystemTimes` minus idle), process time,
`QueryProcessCycleTime` and Windows performance counters. Subtract process time
from system busy time and divide by elapsed time to estimate the other work in
logical-processor equivalents. `% Processor Performance` is a system-wide
performance indicator, not a reading from the specific core running the renderer.
Keep timing runs and telemetry separate: reject irregular telemetry intervals
outside 0.65–1.6 s without trimming the FPS series.

### Results on the i7-12700 (20 logical processors)

`local/aaCPU1/compare.log`, `results.json`, `runs/*/telemetry.json`: all 12 windows
passed the checks, 443 focused intervals, 442 with regular telemetry. Pre-launch
GPU utilization was 3–19%. No other project build held a lock during the timing.
Other CPU use nevertheless ranged from 4.68 at the 10th percentile to 14.60 at the
90th. Median FPS by **measured** external load, pooling the three arms:

| Other logical processors busy | Donington intervals | FPS | Main / render ms | Shibuya intervals | FPS | Main / render ms |
|---|---:|---:|---:|---:|---:|---:|
| <6 | 53 | 59.2 | 8.20 / 15.73 | 35 | 56.5 | 8.94 / 16.49 |
| 6–<10 | 47 | 50.4 | 9.77 / 18.54 | 7 | 58.2 | 7.32 / 15.93 |
| 10–<14 | 88 | 40.9 | 13.73 / 22.77 | 149 | 36.3 | 16.24 / 25.67 |
| ≥14 | 33 | 30.1 | 18.87 / 31.22 | 30 | 25.6 | 24.07 / 36.72 |

This variation occurs even within a run. In the Donington C/B/A order, C went
from about 38 to 58 FPS as other use fell from about 12 to 5. Removing each run's
own mean, the correlation between other use and main time was +0.65, render time
+0.55 and encode time +0.59. These are associations, not independent samples.
There is no historical system counter from which to reconstruct the exact load
at the time of F1611.

For each track and driving interval ordinal, take the A/B pair with closest other
use across the two orders, at most one logical processor apart. This matches
approximately the same race time, not an identical frame. Median **paired** B−A
differences (`match-ab.json`):

| Scene | Pairs | Main ms | Encode ms | Render ms | FPS |
|---|---:|---:|---:|---:|---:|
| Donington | 18 | −0.220 | −0.060 | −0.345 | +1.15 |
| Shibuya | 24 | −0.065 | +0.005 | +0.025 | +0.20 |

The old binary also slows under load. The historical doubling of main time did
not reproduce at comparable load. This does not resolve smaller differences or
the remaining baseline render cost (row 441). On the same matching rule C−B
GPU medians were −0.59 ms on Donington and −0.47 ms on Shibuya.

### Low-load repeat of the private-centre comparison

An independent A/B and B/A repeat with Windows per-process counters gave eight
focused runs, 296 intervals (`local/aaCPU1/external2.log`, `external/`). Median
external use was 1.72 logical processors. Unlike the previous series, all runs
were quiet enough to compare the controls directly:

| Scene | A → B mean FPS | Main ms | Render ms | GPU ms |
|---|---:|---:|---:|---:|
| Donington 1080p | 74.00 → 74.96 | 6.29 → 6.27 | 12.74 → 12.43 | 7.43 → 7.44 |
| Shibuya 1080p | 72.14 → 72.13 | 6.85 → 6.96 | 13.00 → 12.89 | 7.13 → 7.22 |

Using the same nearest-load match as before gave 73 pairs: median B−A main
time +0.065 ms and +0.060 ms respectively. The Windows performance counter for
the WSL VM averaged under 0.01 logical processor in this series. It was not
recorded alongside the earlier high-load intervals; isolated observations
outside those runs are insufficient to assign the earlier load to WSL.
Use `cpu_other` on Windows to check background load in future `frame_stats`
captures. It measures aggregate busy time outside the process and records no
application names.

Checked the in-engine field in two focused 1080p SMAA windows (37 intervals
each). Median absolute error against an external system-minus-process sample
was 0.003 logical processor on each track. Against the independent Windows
PDH `Processor(_Total)\% Processor Time` times the logical processor count
divided by 100, `cpu_load + cpu_other` had a median absolute error of 0.086
and maximum of 0.251. The samplers have slightly different boundaries.
These runs deliberately allowed concurrent compilation to exercise the
counter; they are not FPS benchmarks.

### F1611 private versus shared under low CPU load

`local/aaCPU1/low.log`, `low/results.json`: 16 focused windows, 591 driving
intervals with both orders on each track and resolution. Before comparing FPS,
require each run's median other load below four processors and the absolute
gap within a pair at most one. Seven pairs (517 intervals) qualified.

| Scene | Pairs | GPU ms private → shared | Mean FPS private → shared | Render ms private → shared |
|---|---:|---:|---:|---:|
| Donington 1080p | 2 | 7.435 → 6.905 | 75.88 → 75.52 | 12.30 → 12.39 |
| Donington 1440p | 2 | 10.962 → 10.000 | 71.65 → 73.45 | 12.98 → 12.84 |
| Shibuya 1080p | 2 | 7.195 → 6.615 | 72.33 → 72.99 | 12.85 → 12.80 |
| Shibuya 1440p | 1 | 10.320 → 9.550 | 69.51 → 68.96 | 13.43 → 13.44 |

Equal weight per retained pair: GPU 8.786 → 8.084 ms (−8.0%, 7/7 faster),
FPS 72.75 → 73.27 (5/7 higher), render 12.81 → 12.78 ms. Donington 1440p
gained 1.38 and 2.22 FPS. The excluded Shibuya 1440p pair had the largest
apparent FPS gain (+4.10), but other load fell from 3.12 to 1.32. GPU time
also fell in that pair (10.33 → 9.51 ms). The GPU saving is consistent; the
render thread still limits the frame rate.

## Overlapping command encoding with camera recording

`r_submit` includes waiting for the compute pool to finish command buffers.
In wgpu 29 much of the backend recording happens inside `CommandEncoder::finish`.
F1604 allowed workers to do this in parallel, but they started only after all
cameras finished recording. Once a section is closed, subsequent recording
needs a new encoder anyway. The worker can start on that section immediately.

### Measuring the wait

Local experiment `local/aaSubmit1/experiment.patch` on `2c99e1a8d857`:
timestamp each finish relative to `PendingCommandBuffers::take`, and measure
the whole `take` and the following `Queue::submit` separately. One Windows
release executable with DLAA, RTX 4070/Vulkan, i7-12700, eight compute workers.
Enhanced, 1920×1080, `auto_no_vsync`, seed 1001, 2400 ticks per run. Both
project locks held. The 26 focused runs gave 958 driving intervals, with
median external load per run between 0.99 and 1.79 logical processors.

Selected per-frame medians in milliseconds (`results.json`). Each row is
one exploratory run with tracing enabled. The medians need not add up;
`r_submit` is a median of one-second reports and includes other work.

| Scene | Worker start and additional boundaries | `take` | Queue call | `r_submit` | `render_ms` |
|---|---|---:|---:|---:|---:|
| Shibuya SMAA | Deferred, F1604 boundaries | 2.780 | 0.666 | 3.78 | 13.22 |
| Shibuya SMAA | At F1604 boundaries | 2.260 | 0.688 | 3.34 | 12.25 |
| Shibuya SMAA | Early, before opaque and halfway through replay | 1.255 | 1.233 | 2.34 | 11.20 |
| Shibuya SMAA | Early, after opaque, halfway and after replay | 0.819 | 1.265 | 1.91 | 10.81 |
| Donington SMAA | Deferred, F1604 boundaries | 2.834 | 1.062 | 3.89 | 11.83 |
| Donington SMAA | Early, before opaque and halfway through replay | 0.882 | 1.163 | 2.02 | 10.12 |
| Donington SMAA | Early, before opaque and after replay | 0.917 | 1.141 | 2.06 | 10.03 |
| Shibuya DLAA | Deferred, no optical replay | 2.434 | 0.521 | 3.10 | 13.60 |
| Shibuya DLAA | Early, before opaque | 1.186 | 0.552 | 1.86 | 12.33 |

On Shibuya, with the most common nine-buffer layout, the prefix ended last
in 74% of the baseline frames. Starting that work about 0.84 ms before
`take` left the replay and postprocessing section last in 73% instead.
Splitting that section again after the last span let the workers finish
both halves while the render thread recorded postprocessing. Extra buffers
can cost more in the queue call, so compare the full render time and FPS.

### Shared scheduling rule

Start the prepass and shadow work at the existing main-view marker
before opaque, whether the FPS counter is visible or not. The earlier point
gives the prefix more time to finish on Donington and also helps native
DLAA, where the optical replay is absent. For a sampled opaque backing,
start both existing F1604 sections when closed. For a replay of two or more
spans, close a section at the midpoint and another after the last span.
Every split falls between complete spans, after history writes. On Windows
and Linux the same views are split once more before the transparent draws
(row 689; `GRID_TRANSPARENT_OVERLAP=0` leaves that out). A split
changes neither draw order nor attachments. Submit once at the usual point,
with completed tasks, deferred encoders and prefinished buffers in list order.

`GRID_VIEW_OVERLAP=0` restores the F1604 scheduling boundaries with deferred
finish. The default is on for Windows, Linux and Android; other platforms can
test with `1`. The player's view is split with and without motion blur; until
27 December only views with the Type2 marker were, which a player without
motion blur does not have. Measurements: "Split on Linux" and "Split on
Android" below.
It requires the shared view encoder, parallel finish and a compute pool
with at least two workers. `GRID_LAMP_SPLIT=0` still suppresses replay
splits independently of the prepass boundary.

### Same-executable comparison without tracing

`local/aaSubmit2/paired.json`, `audit.json`, `runs/time~*/`: release with
DLAA, SHA-256 `51AECE4C48B3F16DC6EE5746E75F8F65F95CDC39D5D07DB7CEFCEBF985713719`.
Same setup as the probe, including the 1080p and additional 1440p windowed
tests on the RTX 4070. A = `GRID_VIEW_OVERLAP=0`, B = default. Run both AB
and BA, reversing the scene order in the second block. All 24 runs passed:
886 focused intervals after dropping the first two driving reports per run,
0–1% GPU use before launch, no other project build, median external CPU below
four logical processors and at most one apart within each pair (observed
maximum gap 0.202). Average the two runs' mean reported FPS, inverse p99
frame-time histogram bucket (1% low estimate) and median stage times.

| Scene | FPS A → B | Change | 1% low | `render_ms` | `r_submit` |
|---|---:|---:|---:|---:|---:|
| Donington SMAA 1080p | 77.19 → 92.62 | +20.0% | 60.66 → 75.50 | 12.03 → 9.80 | 3.89 → 1.76 |
| Donington SMAA 1440p | 75.38 → 87.98 | +16.7% | 60.66 → 67.97 | 12.31 → 10.39 | 4.15 → 1.89 |
| Shibuya SMAA 1080p | 73.71 → 86.18 | +16.9% | 57.19 → 66.67 | 12.62 → 10.77 | 3.71 → 1.85 |
| Shibuya SMAA 1440p | 73.61 → 85.17 | +15.7% | 55.73 → 63.05 | 12.51 → 10.78 | 4.18 → 2.22 |
| Donington DLAA 1080p | 66.44 → 72.91 | +9.7% | 54.09 → 58.82 | 13.97 → 12.64 | 3.27 → 1.98 |
| Shibuya DLAA 1080p | 70.25 → 76.99 | +9.6% | 55.60 → 58.87 | 13.50 → 12.29 | 3.08 → 1.83 |

FPS and the 1% low estimate improved in all 12 pairs. Across eight SMAA
pairs, FPS rose 74.97 → 87.99. `r_encode` increased 2.984 → 3.072 ms but
`r_submit` fell 3.980 → 1.929 ms and `render_ms` fell 12.363 → 10.432 ms.
GPU time barely changed (8.269 → 8.247 ms); the main-view work is spread
over three more buffers. On DLAA only the pre-opaque boundary applies:
one more buffer, `r_submit` 3.175 → 1.905 ms, FPS 68.34 → 74.95.
The measurements do not establish 100 FPS or performance on other hardware.

### Window and image checks

`local/aaSubmit2/images2.log`, `images.json`, `dlaa.json`: 28 windows exited
0. Of those, 24 captured six 1080p PNGs each with the FPS counter off, at
ticks 240, 390, 800, 1500, 1515 and 1530. Used the same capture controls
as F1611. A/B/B/A covered Donington, Shibuya and forced night with SMAA,
and Donington with DLAA. Also checked night DLAA, TAA, Off, and all four
DLSS modes. Separate smoke runs covered serial finish, unshared encoders,
private backing without the spectator pair, and a one-thread compute pool.

No consistent visible degradation in the matched road or vehicle images.
The largest SMAA difference between the two runs of each arm was in the
moving sky beams on Shibuya at tick 240: 27,903 of the 29,896 pixels whose
channel ranges were more than 16 apart lay in the top 180 rows, none in
the car or road regions. Across 18 SMAA positions there were 42 such
pixels in the car region and 43 in the road region, with no gaps over 64
in either. These are repeat comparisons, not a pixel identity claim.
Local panels: `before-after.png`, `shi-240.jpg`, `dlaa-ab.png`, `dlss.png`.

### Split on Linux

27 December 2026, RTX 4000 SFF Ada, 1920x1080, frames held at 60 FPS, no
other timing or build on the machine. Mean render schedule in ms over frames
500 to 1050, three runs per arm in the order A B B A A B. A =
`GRID_VIEW_OVERLAP=0`, B = default.

| Scene | A | B | Change |
|---|---:|---:|---:|
| Garage 1 | 3.33 | 2.47 | -0.86 |
| Garage 1 again | 3.16 | 2.49 | -0.67 |
| Garage 2 | 3.39 | 2.73 | -0.65 |
| Garage 3 (28 December) | 3.54 | 2.78 | -0.75 |
| Washington, 11 rivals | 6.26 | 5.35 | -0.91 |
| Shibuya, 11 rivals | 7.36 | 6.42 | -0.94 |
| Washington, no motion blur | 5.48 | 4.99 | -0.49 |

`--garage-preview` 1 and 2 are both garage 1, 3 is garage 2 and 5 is garage 3.
Garage 1 measured beside garage 3 on 28 December: 3.02 to 2.42 ms.

Without the split one buffer, the main view, takes 1.33 of the 1.39 ms the
render thread waits in garage 1 and 1.44 of 1.49 ms in garage 2. With it the
wait is 0.66 and 0.87 ms, and the part after the cut still ends last. Further
cuts before transparency and before postprocessing were tried and dropped:
their gain was within the spread of the runs, and without motion blur the
first of them lost 0.4 ms.

### Split on Android

28 December 2026, Adreno 740, build 7c5ac8e6d, 540 rows, Donington by day, 12
cars on autopilot, eight races of about three minutes in the order A B B A A B
B A. A = off, B = `GRID_VIEW_OVERLAP=1`. Range over the four races of an arm:

| | A | B |
|---|---:|---:|
| FPS | 51.0 to 52.6 | 53.9 to 55.4 |
| Render schedule, ms a frame | 16.25 to 16.57 | 15.07 to 15.36 |
| of it submit, ms | 7.08 to 7.18 | 5.11 to 5.42 |
| Median p99 frame, ms | 26.5 to 26.9 | 25.6 to 26.6 |
| Freezes of 0.38 s and more | 7 | 7 |

The freezes are those of row 903. A Mali phone is not measured.

### Where native AA spends CPU time (row 485)

For the same 1080p runs, `local/aaSubmit2/cameras.py` splits `enc` by
camera and marker. These are **means** of the one-second reports with
overlap on. `lead` starts at the end of the last marked camera (or at
graph start). It includes any unmarked intervening camera schedules.

| Scene | Mode | `r_encode` | Main lead | Prepass | Opaque | Transparent | Post | Other marked cameras | Tail |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|
| Donington | SMAA | 2.893 | 0.733 | 0.832 | 0.235 | 0.889 | 0.125 | 0 | 0.079 |
| Donington | DLAA | 4.129 | 2.742 | 0.569 | 0.168 | 0.183 | 0.368 | 0 | 0.100 |
| Shibuya | SMAA | 3.302 | 0.020 | 0.498 | 0.260 | 1.457 | 0.127 | 0.866 | 0.077 |
| Shibuya | DLAA | 3.603 | 1.093 | 0.433 | 0.220 | 0.290 | 0.384 | 1.091 | 0.097 |

The main lead difference (+2.009/+1.073 ms) exceeds the net difference
because DLAA spends less time on transparency. The DLSS node runs later,
in early postprocessing. `native_thin_view.rs` creates a separate 4×
camera one order before the main view. Its `OpaqueCompanionGraph` has
no Core3d markers, so the lead is a place to look for this cost, not a
direct measurement of the companion's draw time.

### Frame budget with encoder overlap (rows 441, 485)

The default arm of the same low-load measurements above covers 12 windows,
443 one-second reports and 37,268 frames. Times are means of interval means
(ms); the percentage counts individual frames from `frames - over10`, not
the histogram's 10–10.5 ms bucket. `Render + X` is `render_ms + extract_ms`,
a wall-clock interval that can include waits. The main update and GPU can
run in parallel with it. Do not add them.

| Scene | Mode | Frame | ≤10 ms | Render + X | GPU phases | GPU span | Reports with span ≥10 ms |
|---|---|---:|---:|---:|---:|---:|---:|
| Donington | SMAA 1080p | 10.87 | 26.3% | 10.76 | 6.93 | 6.97 | 0/73 |
| Donington | SMAA 1440p | 11.46 | 14.7% | 11.35 | 10.19 | 10.25 | 39/74 |
| Shibuya | SMAA 1080p | 11.72 | 13.0% | 11.61 | 6.53 | 6.57 | 0/74 |
| Shibuya | SMAA 1440p | 11.85 | 11.7% | 11.75 | 9.38 | 9.44 | 15/74 |
| Donington | DLAA 1080p | 13.80 | 0.0% | 13.70 | 4.47 | 6.86 | 0/74 |
| Shibuya | DLAA 1080p | 13.13 | 1.1% | 13.03 | 3.77 | 4.67 | 0/74 |

`frame_split.rs` reports `gpu_ms` as the **sum of marked phases**.
On Windows the timestamp range from graph begin through the end of
the camera driver is `gpu_ms + g_gap` (rounded separately; no bad or
lost samples in this series). That includes unmarked camera schedules
and any gaps between passes. In particular the 4× native companion has
no Core3d markers. Comparing phase sums alone understates its cost.
The range is elapsed GPU time, not measured GPU utilization or an
isolated duration for that camera. In Donington 1440p the phase sum
reaches 10 ms in 38 intervals; the full range does so in 39.

`main_ms + extract_ms` averaged below 10 ms in all 443 reports, while
`render_ms + extract_ms` reached 10 ms in 417. At 1080p start with render
thread preparation and recording. At 1440p the GPU also needs attention.
Whole-mesh uploads occur on only 1.4–2.2% of frames by mean interval
share; `r_meshes` includes extraction commands, asset preparation and
specialization. Do not attribute that entire stage to uploads. In-place
streaming writes are separate. Evidence: `local/aaSubmit2/budget.py`,
`budget.json`, `budget-ru.png`.

### Measuring coverage cost on a busy machine

The low-load whole-window comparisons above remain a reference. When
background work persists, keep recording both orders of each comparison.
Use the same build and driving script, with a matching scene, AA mode
and resolution. Compare the same driving second **within the original
pair**. Discard unfocused runs, the first two driving reports, irregular
CPU samples and reports outside 60–65 simulation ticks/s. Require elapsed
time adjusted for the warmup cutoff within 250 ms, external
CPU within one busy logical processor and Windows `% Processor Performance`
within 5% relative. The latter is a system-wide proxy for effective frequency,
not the clock of the render thread. Split out comparisons with both sides
at or above four external processors, both below four, or crossing four.
For runs with Windows GPU Engine counters, sum external 3D utilization
by physical engine, excluding the game PID. Compare the busiest engine
within five percentage points, rejecting missing readings. Record game
3D load separately. Selection uses neither FPS nor the stage time being
compared.

**Align the race, not just the report number.** A first positive report
can contain only one tick or almost a second of driving. Even after
discarding the first two, the same report index differed by up to 66
ticks in the Donington transfer trial. Reconstruct the tick delta of
each report including warmup as `round(sim_ticks_per_s × frames ×
avg_ms / 1000)`; check rounding residuals below 0.25 ticks and compare
against the surrounding `drive_sample` ticks. Require a unique one-to-one
match with both start and end within 15 ticks (240 ms). Add 16 ms per
tick preceding the first retained interval to each elapsed clock.
`local/aaSubmit2/verify_pairs.py` performs this extra check on saved
captures; `load_match.py` preserves the earlier ordinal-only results.

Cross-check this rule on the earlier low-load overlap A/B runs with
coverage unchanged. Ordinal matching kept 253 of 293 eligible SMAA seconds and 130
of 147 DLAA seconds. All 12 pairs retained the same FPS direction.
Averaging the percentage gain of each pair, the full and matched runs
gave +17.34% and +17.15% for SMAA, +9.67% and +9.82% for DLAA. One
Donington 1440p pair moved from +18.11% to +14.65%. Use both orders
and report the spread, especially for smaller changes. This checks
the selection method on known low-load data; it does not establish
the same FPS gains under load. Race-tick alignment retained 385/440
seconds (58 shifted), +16.87% SMAA and +9.82% DLAA, still positive in
all 12 pairs. `local/aaSubmit2/recheck.py` and `tick-recheck.json` also
confirmed that no intervals shifted in either companion control below
or in the subsequent indirect pilot.

The diagnostic control `GRID_NATIVE_THIN_COMPANIONS=0` changes how thin
details are drawn, so it only helps locate the cost. In the first four
1080p DLAA pairs, 54 matched seconds had higher `r_encode` with the
companion enabled, in both run orders. Of those, 24 had high load on
both sides: median paired difference +1.785 ms on Donington (18), +0.750
on Shibuya (6). The main-camera lead increased by 2.125 and 1.095 ms
respectively. These are repeated observations from four pairs, not
54 independent trials. GPU contention was not controlled per interval;
do not infer a GPU saving or predict a player's FPS from this control.
The repeat, stopped early by the previous idle cutoff, supplied another
19 high-load matches in the on → off order. All had higher `r_encode`
with the companion (+2.160 ms median on Donington, +1.290 on Shibuya).
The optimization comparison must retain four-sample coverage in both arms.

### Depth replay and eligibility (row 485)

The direct/indirect pilot (`local/aaNative1/experiment.patch`) kept the
companion enabled in both arms. Indirect mode used the normal Bevy
preprocessing and indirect parameter builds before drawing. The CPU
timers bracketed recording the opaque + cutout depth pass, then current
coverage and optical work. Means of the two per-run means, 1080p DLAA,
with actual composition counts from the same driving intervals:

| Scene | Submission | Recorded depth, µs | Coverage + optics, µs | Composed / attempted |
|---|---|---:|---:|---:|
| Donington | Direct | 845 | 392 | 4,615 / 4,621 |
| Donington | Indirect | 289 | 319 | 4,318 / 4,323 |
| Shibuya | Direct | 1,076 | 16 | 8 / 4,429 |
| Shibuya | Indirect | 445 | 12 | 10 / 4,600 |

These are descriptive timings under variable load. Adding a five-point
external 3D load tolerance to the CPU tests left only eight matched
seconds out of 147. There is no reliable whole-frame benefit established
for indirect drawing. The composition guard stopped the image run.

The low Shibuya composition rate also occurs in the direct control.
`native_thin_optical::split_phase` rejects active screen-space transmission
because it needs the underlying main HDR colour. The old path records
the entire private scene depth and coverage **before** discovering that
the result cannot be composited. Donington normally needs the result.
Test planning the optical foreground once before either private pass.
On refusal the native draw must retain its geometry, the scratch bins
must still be restored, and history must reset on the same transitions.
Do not skip the entire camera based on a previous frame's result.

### Early optical check: composition and image controls

The pilot builds the current foreground plan once. On refusal the control
still records private scene depth and sample coverage, then drops the result;
the candidate returns before either pass. The independent `close_scratch`
system returns borrowed bins in both cases. `open_native` can only detach
the main geometry on a complete frame and still handles history transitions.
The control tests the cost of the discarded passes, not the cost of moving
the plan itself.

`local/aaNative2/visual.log` and `coverage-audit.json`: 20 fixed-tick capture
windows plus two ordinary SMAA smoke runs. Among 36,051 logged decisions
between the first and last decision of each capture, every frame number
occurred exactly once (composed or refused). Donington DLAA and DLSS Quality
composed 6,724/6,736 before and 6,843/6,855 after. Both groups had 16
transitions between composition and fallback. The transient refusals
involved optical pipelines and reduced smoke bindings. Their exact timing
varied between repeats. These counts do not measure the total number of
frames presented or prove identical transitions on identical ticks.

Shibuya used the main draw throughout the shorter 1,560-tick captures:
11,028 late and 11,432 early refusals. The 2,400-tick indirect pilot above
also visited a short eligible section. A track-wide disable would be wrong.

120 images: ABBA for DLAA on both tracks, DLSS Quality on Donington
and Performance on Shibuya; AB for Balanced and Ultra Performance on
Shibuya. Checked 36 scene/tick combinations including 24 with F1619
controls. No visible regression in the unamplified panels. At Donington
tick 800 the aerial was visible in 27 of 29 test rows in all eight shots
(median contrast 11 levels for DLAA, 10–11 for Quality). The largest
repeat-separated difference was again above the road at Shibuya tick 240,
with moving sky beams. Evidence: `transition-audit.json`, `scene-check.json`,
`roof-dlaa.png`, `roof-dlss-quality.png`, `comparison-ru.png` and `sky-check.png`.

### Early optical check: timing under load (row 485)

`local/aaNative2/timing2.log`, `verification.json`, `initial-matched-report.json`:
16 focused windows, both orders in each cell. The first launch stopped
before opening a window: a legacy memory cutoff rejected 3,882 MiB
resident with 0% utilization. The rerun measured external 3D load rather
than inferring it from resident memory. Of 590 intervals 588 had GPU
engine readings; external usage reached 76.77%. Tick and load matching
retained 74 of 294 aligned seconds. Median savings are paired A minus B
in ms; FPS is the mean of the same matched reports in each arm.

| Scene | Seconds | Lower encode / span / frame | Encode saved | GPU span saved | Frame saved | FPS A → B |
|---|---:|---:|---:|---:|---:|---:|
| Shibuya DLAA 1080p | 27 | 27 / 26 / 27 | 0.810 | 0.640 | 0.940 | 73.37 → 78.78 |
| Shibuya DLAA 1440p | 19 | 19 / 18 / 18 | 0.840 | 1.360 | 1.210 | 72.85 → 79.11 |
| Shibuya DLSS Quality 1080p | 13 | 13 / 13 / 7 | 0.810 | 1.120 | 0.460 | 68.25 → 70.20 |
| Donington DLAA 1080p | 15 | 4 / 5 / 5 | −0.110 | −0.020 | −0.650 | 69.45 → 67.33 |

Shibuya: the camera lead dropped 1.020 ms, `r_encode` 0.810 ms and
`g_gap` 0.920 ms. These overlap; do not sum them. Both orders gained
encode time (AB 16/16, BA 43/43), including the three matches with both
external CPU readings ≥4, 50 with both <4 and six crossing the threshold.
Only one match had both external GPU loads ≥10%. Halving the CPU,
performance and GPU tolerances retained 26 seconds with median savings
0.835 ms encode, 0.995 ms GPU span and 1.075 ms frame. Frames ≤10 ms
rose from 5/4,284 to 160/4,568, still well short of sustained 100 FPS.

Donington: the initial result failed the 0.35 ms frame regression guard.
BA saved 0.240 ms in seven seconds while AB lost 0.860 ms in eight.
In AB the main thread also slowed 0.495 ms; render time excluding encode
and submit plus extraction rose 0.500 ms. Those measurements do not
isolate a causal slowdown in the companion. All 15 matches had external
GPU usage <10%, 12 had both CPU readings below four and three crossed
four. The seven stricter matches saved 0.050 ms frame time, with essentially
flat encode and GPU span. Keep the failed initial result and repeat the
1080p control in both orders before accepting this change.

The repeat added 16 windows. In Donington DLAA 1080p, the first arm
lost focus in pairs 3 and 4 (1,764 and 924 unfocused frames respectively).
Exclude both complete pairs, leaving just four AB and three BA matches
in the repeat. These saved 0.330 ms frame time, but the pooled 1080p
median over 22 seconds still lost 0.555 ms (strict 11 saved 0.050 ms).
The validation guard stopped. Replace only the two unfocused pairs in
their original orders, keeping the initial and repeat series intact.
`local/aaNative2/validation.log`, `validation/verification.json`,
`pre-retry-verification-all.json`, `local/aaClean1/decision.log`.

The unaffected Shibuya data now cover eight pairs and 66 matched
seconds. Encoding improved in 66/66 (median saving 0.820 ms). Median
GPU span and frame time improved in seven of eight pairs. The pooled
frame-time saving was 0.950 ms; halving the three load tolerances left
27 seconds and 1.080 ms. The two added DLSS Quality pairs contributed
only seven matches, so do not project this gain across DLSS modes.

**Reject the full preflight.** Replacing the two unfocused pairs gave
15 matched Donington 1080p seconds in the repeat (11 AB and four BA).
That missed the five-per-order minimum. The repeat saved 0.170 ms per
frame, but pooling all 30 seconds lost 0.445 ms, beyond the 0.350 ms
limit. Encoding lost 0.065 ms and GPU span saved 0.005 ms. The strict
14 seconds saved 0.040 ms per frame. The sign still depended on order
and load; these data neither prove a causal slowdown nor justify moving
the entire optical plan. The rejected code and data remain under
`local/aaNative2/` (`experiment.patch`, `retry.log`, `verification-all.json`).

**Simulation control.** The 14 marking pairs and 18 full-preflight
pairs had identical `drive_script_complete` poses and velocities within
each pair, including the two excluded for focus. All 67,764 reported
tick poses also matched (2,157 per Donington pair and 2,067 per Shibuya
pair). These are logged poses, not an assertion that all simulation
state was identical. See `local/aaNative3/pilot-poses.json`.

### Reject incompatible transmission before drawing (row 485)

The narrower version moves just the existing transmission test. Read
both views' current sorted transmission lists before touching scratch
depth. If either list is absent or nonempty, or the resource is missing,
the optical pass cannot supply the main HDR colour needed by refraction.
Return without recording private depth and coverage. `close_scratch`
still restores the bins. Only a completed frame can remove geometry from
the native draw. Keep the 4× camera and depth, smoke readiness, pipeline
checks, foreground split and history transitions on the existing path.

`local/aaNative3/candidate.patch` includes the marking change in both
arms. With `GRID_NATIVE_THIN_PREFLIGHT=0`, record the redundant scratch
commands on rejection; the default skips them. Both arms make exactly
the same transmission decision. `native_thin_transmission skip_scratch=`
is printed once, on **first rejection**, not on startup. If absent from
both arms, neither executed the switch and their difference measures
control noise. This experiment isolates skipped commands; it does not
measure the cost of moving the test relative to F1619.

**Timing.** `local/aaNative3/timing.log`, `verification.json`,
`initial-matched-report.json`: 21 launches, one Shibuya DLAA 1440p
window lost focus and was replaced, leaving ten focused AB/BA pairs.
Every Shibuya run logged a transmission rejection. Among 216 eligible
seconds, 42 matched across four pairs. Both arms had at least four
logical processors busy outside the game in all matches (means 6.06
and 6.07). Mean FPS and median paired savings in ms:

| Shibuya | AB / BA seconds | FPS A → B | Encode saved | GPU span saved | Frame saved |
|---|---:|---:|---:|---:|---:|
| DLAA 1080p | 7 / 0 | 56.34 → 61.04 | 1.160 | 0.720 | 1.230 |
| DLAA 1440p | 9 / 2 | 54.11 → 57.23 | 1.260 | 1.430 | 1.030 |
| DLSS Quality 1080p | 0 / 24 | 59.92 → 65.28 | 1.150 | 0.385 | 1.225 |

Encoding improved in 42/42, GPU span in 39/42 and frame time in 40/42.
All four contributing pairs improved median frame time. Pooled median
savings: 1.150 ms encode, 0.680 ms GPU span, 1.225 ms frame. The stricter
19 matches saved 1.080, 0.440 and 1.220 ms respectively. Only the 1440p
cell retained both orders; do not rank the modes. Mean render plus
extraction fell from 17.40 to 16.08 ms. Neither arm had any frames
within 10 ms in these matches (2,444 A and 2,643 B).

On Donington neither arm logged a rejection in eight runs. Of 145 eligible
seconds 23 matched, 10 at 1080p and 13 at 1440p. Median frame time at
1080p rose 0.035 ms; the 0.750 ms saving at 1440p is **not** a treatment
effect. Only one 1080p AB second matched, below the five-per-order
minimum. Four further 1080p pairs ran in alternating order on the same
binary, leaving the Shibuya sample fixed.

**Control result and decision.** No transmission rejection in any of
16 Donington runs. At 1080p, 25 matches (seven AB and 18 BA) gave median
savings of 0.010 ms frame and 0.020 ms GPU span, within the original
0.350/0.250 ms limits. The AB frame median lost 1.450 ms while BA gained
0.090 ms even with identical command paths. Do not treat either as a code
effect. Across both sizes, 38 of 288 seconds matched. All 38 had both
external CPU readings ≥4 and ten had both external GPU readings ≥10%.
All 14 final timing pairs across both tracks matched 29,658 reported tick
poses and their final pose and velocity. Accept the narrower check for
the consistent reduction in wasted encoding on rejection. Successful
coverage still has a cost. `local/aaNative3/control.log`, `audit-all.json`,
`verification-all.json`, `verification-all-budget.json`, `stages-ru.png`.

**Final-candidate window checks.** `local/aaClean1/windows.log`,
`images.json`, `outside-range.json`: release `12625A1C86DA`, 14/14
interactive Windows/Vulkan runs. Eleven runs captured 66 single-step
1080p frames (SMAA Ultra including forced night, Off, TAA, DLAA and all
four DLSS modes). Three 1440p runs used ordinary interpolation, SMAA,
DLAA and DLSS Balanced. The rejection marker appeared in all four
Shibuya native capture runs and neither Donington native run. All 31
available comparisons against the first run of each reference arm
matched the final logged pose and velocity. F1619 supplied references
for 54 of 66 images; the other 12 use the earlier experiments.

No visible loss of markings, glass, lamps or roof detail in the matched
panels `spatial-ru.png`, `native-ru.png`, `markings-native-ru.png` and
`roof-ru.png`. At Donington tick 800 the aerial was present in 27/29
rows in the reference and candidate, median contrast 11 in DLAA and
10 in DLSS Quality. These images are not bit-identical. With the
per-channel range of the available reference repeats, at most five
lower-half pixels exceeded that range by more than 16 levels in SMAA;
the largest native difference by that measure was 672 pixels in Shibuya
DLSS Ultra Performance. No amplified differences were used for acceptance.

### DLAA cost after bindless materials (row 485)

Re-measured on 177ecb7ef (F1654, bindless mapped lights), with the
diagnostic switches of this row in one `--features dlaa` executable.
1080p, windowed, no vsync, Enhanced, seed 1001, 2400 ticks, two runs
per arm in ABBA order under the exclusive gpu lock. Values are means of
the per-run means after the race start; `lead` is the main camera's
unmarked encoder interval, which holds the 4x companion camera.
Script and tables: `local/row485/ab.ps1`, `split.py`, `chain.out`.

| Scene | Arm | FPS | render_ms | r_meshes | r_queue | r_sort | r_bind | r_encode | lead | cpu_other |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| Donington | SMAA | 92.4 | 9.85 | 1.61 | 0.14 | 0.51 | 0.91 | 2.65 | 0.01 | 2.05 |
| Donington | DLAA | 72.0 | 12.86 | 2.01 | 0.40 | 1.01 | 1.06 | 4.42 | 2.00 | 2.11 |
| Donington | DLAA, no occluders | 76.1 | 12.09 | 2.01 | 0.39 | 1.01 | 1.05 | 3.89 | 1.29 | 2.25 |
| Donington | DLAA, indirect companion | 72.8 | 12.68 | 2.02 | 0.40 | 1.01 | 1.46 | 3.53 | 0.94 | 2.25 |
| Shibuya | SMAA | 78.3 | 11.72 | 2.41 | 0.21 | 0.38 | 1.09 | 3.38 | 0.00 | 2.64 |
| Shibuya | DLAA | 76.1 | 12.15 | 2.76 | 0.47 | 0.65 | 1.24 | 3.20 | 0.17 | 2.27 |
| Shibuya | DLAA, no occluders | 73.8 | 12.55 | 2.86 | 0.49 | 0.67 | 1.28 | 3.29 | 0.17 | 2.72 |
| Shibuya | DLAA, indirect companion | 71.4 | 13.03 | 2.83 | 0.48 | 0.66 | 1.57 | 3.41 | 0.25 | 2.60 |

`GRID_THIN_OCCLUDERS=0` skips the opaque and cutout draws into the 4x
depth (wrong image, cost only). `GRID_THIN_INDIRECT=1` leaves
`NoIndirectDrawing` off the companion and builds its indirect
parameters in `OpaqueCompanionGraph`. `GRID_THIN_COST=1` times the
recording inside `draw_scratch` on the CPU. These three switches were
measurement code only and are not on main (patch kept machine-local in
`local/row485/diag_geometry.patch`).

Observations:

- DLAA still costs 3.0 ms of render time over SMAA on Donington, where
  every frame composes, and 0.4 ms on Shibuya, where transmission
  rejects every frame (Shibuya's noise across arms is about 0.4 ms). The
  lead, +1.99 ms, is the same as F1619 measured before F1626 and F1654.
- Besides the lead, the companion adds 0.40 ms of `r_meshes`, 0.26 ms of
  `r_queue` and 0.50 ms of `r_sort` on Donington. The last two remain
  on Shibuya (+0.26, +0.28), where nothing is drawn.
- Recording the occluders takes 0.75 ms inside `draw_scratch`
  (282 opaque batches and 276 cutout draws, all direct). Removing them
  cuts the lead by 0.71 ms and render time by 0.77 ms. The coverage and
  optical recording after them take 0.34 ms.
- With indirect drawing the occluder recording falls to 0.16 ms (53
  multi-draws, 19 cutout draws) and the lead to 0.94 ms, but `r_bind`
  grows by 0.40 ms and `r_prepare` by 0.13 ms. Render time falls only
  0.18 ms on Donington and rises 0.9 ms on Shibuya, so indirect drawing
  alone is not the fix.
- The companion renders its own three directional shadow cascades:
  `shadow_views` is 6 with DLAA and 3 with SMAA, and `d_shadow` rises
  from 87 to 629 draws, because the companion's cascades are drawn
  directly. Its view has the main camera's transform and projection
  without jitter, so these cascades repeat the main camera's.
- The colour the occluders write into the companion target is not read:
  coverage writes its own mask, the optical pass writes
  `layers.foreground` and `compose` reads only those layers. Only the
  4x depth is used.

#### Fix: the companion leaves the sun cascades out

`native_thin_view::no_companion_shadows` removes the companion from every
light's `CascadesFrusta` after `UpdateLightFrusta`, as `cockpit.rs` does
for the macOS mirror, and the patched `prepare_lights` then creates no
shadow views for it; `OpaqueCompanionGraph` no longer runs
`per_view_shadow_pass`. The optical pass binds no lights or shadows and
takes the foreground colour from the main view's source, so the
companion's shading never reaches the image.

Same build (`local/row485/ab2.exe`, sha256 4EB689787BA0...), same
settings as above, two runs per arm in ABBA order under the exclusive
gpu lock; `casc` restores the companion's cascades through a temporary
`GRID_THIN_SHADOWS=1` switch (removed before commit).

| Scene | Arm | FPS | render_ms | r_encode | lead | r_submit | cpu_other | g_gap | shadow_views | d_shadow |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| Donington | SMAA | 85.1 | 10.86 | 3.01 | 0.01 | 2.12 | 3.59 | 0.12 | 3 | 87 |
| Donington | DLAA, cascades | 72.1 | 12.84 | 4.40 | 2.01 | 1.93 | 1.84 | 2.59 | 6 | 630 |
| Donington | DLAA, fix | 73.9 | 12.52 | 4.19 | 1.52 | 1.64 | 2.47 | 1.07 | 3 | 88 |
| Shibuya | SMAA | 80.4 | 11.39 | 3.14 | 0.00 | 2.47 | 1.77 | 0.13 | 0 | 0 |
| Shibuya | DLAA, cascades | 77.0 | 12.01 | 3.19 | 0.16 | 1.87 | 1.98 | 0.14 | 0 | 0 |
| Shibuya | DLAA, fix | 77.9 | 11.84 | 3.16 | 0.16 | 1.86 | 1.70 | 0.14 | 0 | 0 |

- On Donington the lead falls 0.49 ms (both runs: 0.45 and 0.54), the
  GPU gap behind the render thread (`g_gap`) falls 1.52 ms (both runs
  1.5), the companion's 542 cascade draws are gone and `r_submit` falls
  0.29 ms. The mean render time falls 0.32 ms, but the fix's first run
  had a busy CPU (`cpu_other` 3.18 ms); the runs matched by `cpu_other`
  (1.76 and 1.71 ms) differ by 0.74 ms (12.03 and 12.77).
- Shibuya races at night without cascades, so both arms draw the same
  and differ by noise only.
- After the fix DLAA still costs about 1.7 to 2.0 ms of render time over
  SMAA on Donington. What remains is the occluder recording (0.75 ms,
  full PBR pipelines for a depth-only use), the companion's queue and
  sort (also on rejected frames) and the coverage and optical passes;
  backlog rows 550,
  552,
  551 and
  553 hold them.
- Images: tick-locked window shots at tick 1500 on Donington, 1080p,
  fix against cascades for DLAA and the four DLSS modes
  (`local/row485/shots`, `shotdiff.py`). Outside the FPS overlay the
  arms differ by a mean of 0.49 (DLAA) to 0.97 (Ultra Performance)
  levels of 255, on tree and car edges. A repeat of the same arms
  (`local/row485/shots_rep`) gives the same size between two runs of one
  arm: DLAA 0.51 and 0.53, Ultra Performance 0.99 and 0.86, with 0.07 to
  0.39 % of pixels above 16 levels in every pair. Fences and wires look
  the same by eye; the difference is temporal noise, not the fix.

### Render preparation after encoder overlap (rows 417, 441)

For the candidate windows in the initial native comparison, `render_ms`
plus `extract_ms` reached 10 ms in 74/74 matched reports. `main_ms` plus
extraction reached it once and the measured GPU span never did. In Shibuya
DLAA 1440p the means were 12.68 ms render plus extraction, 7.36 ms main
plus extraction and 5.38 ms GPU. The three broad preparation intervals
`r_meshes`, `r_prepare` and `r_bind` accounted for 2.34, 1.08 and 1.78 ms
of that render budget. With the marking candidate in the separate SMAA
comparison, render plus extraction reached 10 ms in 158/161 reports and
the GPU span did so in 50/78 at 1440p versus 8/83 at 1080p. Different
background loads and scenes preclude an AA ranking from these series.
See `local/aaSubmit2/postcheck_budget.py`, `local/aaNative2/verification-budget.json`
and `local/aa476b/verification-all-budget.json`.

`local/aaPrep1/sample.py` used the existing Windows `sample_profile.py` on
the early optical check build. Each 1080p window drove 1,700 ticks. Sample
threads with changed cycle counts from the third driving report to script
completion, requesting a 3.7 ms sampling interval. `symbols.py` restored
the leading underscore on Rust v0 symbols for the NDK's `llvm-cxxfilt`
(LLVM 21.0.0). Of 2,110 names submitted, one truncated name did not resolve.
Exclude stacks whose innermost symbol matches the listed NT wait, delay,
queue, UI or worker calls in `symbols.py`. The remainder still includes
blocking calls and profiler overhead. Counts are not CPU shares or timings.

| Scene | All stacks | Retained | `prepare_preprocess_bind_groups` | Cache `begin_frame` | Bin unpacking groups | Of those, reached `device_create_bind_group` |
|---|---:|---:|---:|---:|---:|---:|
| Donington DLAA | 31,457 | 2,023 | 25 | 7 | 17 | 14 |
| Donington SMAA | 25,638 | 1,795 | 32 | 9 | 18 | 9 |
| Shibuya SMAA | 28,352 | 1,758 | 24 | 9 | 13 | 9 |

These are inclusive stack counts within the preprocessing system. All
three runs used the F893 cache. Among 81 retained preprocessing stacks,
48 involved bin unpacking and 25 involved starting the cache frame
(including eviction). F874 in [PERFORMANCE](PERFORMANCE.md) identified
the changing metadata offset as a common source of misses. A candidate
is to bind one 256-byte record at offset zero, then pass the existing
`metadata_index.uniform_offset()` at dispatch as a dynamic uniform offset.
Keep the storage buffers, metadata order, dispatches and cache key checks
intact. First measure creations and evictions and distinguish them from
the other systems included in `r_bind`. A hit-rate change on its own
does not establish a frame-time improvement.

`local/aaPrep1/samples/*/stacks.json`, `names.json` and `profile.json`.
Each run had 24 focused driving reports after the sampling start; median
external CPU was 4.24, 6.96 and 6.47 logical processors respectively.

### Multisampling dependencies (Q59)

The Advanced screen already lists 2×, 4× and 8× MSAA. The default stored
level is 2×, but `graphics_options::knobs` only tests for Off. Treating the
stored level as the main camera's new sample count would change the default
on existing installations. Enhanced sets `Msaa::Off`, and Type2 Swig also
requests a single-sample motion input. The private 2× optical attachments
and 4× thin companion are independent of the main camera's sample count.

There is a useful starting point for a separate desktop experiment:

- `track_grade.rs` queues `motion_ms` on macOS only. `track_grade.wgsl`
  `swig_ms` tests the velocity of **four** samples before blurring the
  resolved colour. Two or eight samples require a count-aware loop.
- The vendored `bevy_pbr/src/ssao/mod.rs` extraction guard admits only Off
  or macOS 4×. Its multisampled depth and normal paths both read sample
  zero. Reduced smoke already has separate depth layouts.
- `encoded_lamp_owner` requires single-sample colour and depth, and
  `object_samples` specializes from single-sample pipelines. Both need
  an explicit compatible treatment before offering full-view MSAA.
  Checking only that a window opens would miss a lost replay path.

Check the adapter's support for the requested sample count across all
attachments and colour resolves, preserve the normal SMAA path, and test
Type2 motion, occlusion, smoke, glass, markings and lamp coverage together.
These are source observations, not a Windows MSAA compatibility result.

`local/aa466a/vulkan-samples.json`: queried the system Vulkan loader's
`vkGetPhysicalDeviceImageFormatProperties` for 2D optimal-tiling sampled
images with colour or depth attachment usage, no create flags. The RTX
4070 and Intel UHD 770 both reported 1, 2, 4 and 8 samples for `Rgba16Float`,
`Rgb10a2Unorm`, `Rg16Float`, `Depth32Float`, `Rgba8UnormSrgb`,
`Bgra8UnormSrgb`, `Rgba8Unorm` and `R8Unorm`. The profiled RTX 4070 device
logged `TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES`. This establishes the
driver's advertised image counts for those usage pairs only. Still check
the full wgpu usage sets and actual resolves at runtime.
