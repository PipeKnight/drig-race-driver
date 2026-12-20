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
Both passes already reject alpha-to-coverage. The 2× replays have different coverage
shaders and remain independent. Paint updates **both** layers at the original stock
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

Start the prepass and shadow work at the existing Type2 main-view marker
before opaque, whether the FPS counter is visible or not. The earlier point
gives the prefix more time to finish on Donington and also helps native
DLAA, where the optical replay is absent. For a sampled opaque backing,
start both existing F1604 sections when closed. For a replay of two or more
spans, close a section at the midpoint and another after the last span.
Every split falls between complete spans, after history writes. A split
changes neither draw order nor attachments. Submit once at the usual point,
with completed tasks, deferred encoders and prefinished buffers in list order.

`GRID_VIEW_OVERLAP=0` restores the F1604 scheduling boundaries with deferred
finish. The default is on for Windows; other platforms can test with `1`.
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
