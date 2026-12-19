# Anti-aliasing cost: SMAA against DLAA (row 420)

Row 420 asked why SMAA is slower than DLAA at the same resolution. The [December 19 change](#parallel-finish-and-marking-bounds)
keeps SMAA Ultra and cuts the work on the critical path of the transparent replay. The December 18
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

## Lane-load candidate (not measured, not landed)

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
   the 16,384-triangle extraction budget keeps the previous bounds. `GRID_LAMP_MARKING_BOUNDS=0`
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
