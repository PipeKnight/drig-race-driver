# Desktop FPS regression after v0.1.1 and the lamp replay cuts (December 2026)

12 December 2026, Claude Code. Why desktop FPS fell from about 156 (v0.1.1) to about 56 on Donington, and the measured
cuts to the encoded lamp replay (the render-thread cost of the owner-accepted lamp and glass look). [O] = observed or
measured, [I] = interpretation. Related: [PERFORMANCE.md](PERFORMANCE.md), [CAR_REFLECTIONS.md](CAR_REFLECTIONS.md),
[PIPELINE_WARMUP.md](PIPELINE_WARMUP.md).

All runs: i7-12700, 1280 x 800 windowed, no vsync, release profile, `local/perf-l03/bench.ps1`. Between separate runs the
noise is about ±10 % (other sessions build at night), so a variant's gain is read from an in-process A/B
(`GRID_LAMP_SPAN_AB=N` alternates the variant every N frames in one run and prints `lamp_span_stats variant=on|off`).

## Where the time went

| Build | Track | FPS | render_ms | r_submit | gpu_ms |
|---|---|---|---|---|---|
| v0.1.1 (381f39d9d) | Donington | 156.5 | 5.79 | | 2.25 |
| main (7dc0a6d03) | Donington | ~56 | ~17 | 8.4 | 7.4 |
| main, lamp replay off (measurement only) | Donington | 74.9 | 12.46 | 4.50 | 4.19 |
| main | Le Mans 24 | 31.8 | 30.37 | | |

- [O] The render thread is the bottleneck (render_ms about 2.3 x gpu_ms). Most of the loss arrives with ff3a9d95b, the
  owner-accepted graphics change, so the fix is to make those features cheaper, not to drop them.
- [O] The encoded lamp replay alone costs about 4.5 ms of render thread on Donington; it is the largest single item.
- [I] Its cost scales with the number of render passes, not with pixels: each cover span opens a seed transfer, a
  cover pass and a merge transfer (lane optics: a depth copy and five passes).

## Cut 1: fewer lamp replay passes

What the replay draws: the transparent phase is split into stock spans (drawn normally) and cover spans (lamp lenses,
windows and glass drawn in RGB10A2 encoded space and merged back). Without it, lamp lenses and car glass lose the
original's integer-alpha blending look: halos and glass tint return to Bevy's linear blending.

Changes (general, all tracks and cars):

1. A stock span is one render pass over all its phase ranges (was one pass per range) and paints the opaque backing
   once.
2. A cover batch that is screen-apart from the stock items between it and the previous compatible cover span joins that
   span ("hoisting"). It joins only when it is also apart from that span's own covers, so blending order inside the
   encoded space never changes (the first version, which hoisted over overlapping covers, changed the Le Mans player
   car's rear deck, crop max 53, mean 3.98).
3. Small covers (screen box under `GRID_LAMP_SMALL_PX` at 800 px height, scaled with the window) take the stock path.
   They are distant cars' lamps and windows a few pixels across.

Span counts per frame (`lamp_span_stats`, 600-frame windows):

| Track | Variant | cover spans | stock spans | small covers |
|---|---|---|---|---|
| Donington | off | 25.9 | 10.1 | 0 |
| Donington | merge + small 32 px | 18.6 | 10.5 | 7.4 |
| Donington | merge + small 64 px | 9.7 | 6.3 | 17.1 |
| Le Mans 24 | off | 6.9 | 7.0 | 0 |
| Le Mans 24 | merge + small 32 px | 3.3 | 4.2 | 3.5 |
| Le Mans 24 | merge + small 64 px | 1.9 | 2.9 | 4.2 |

- [O] Merging alone saves only about 3 cover spans: most consecutive cover spans differ in lane type (lane optics vs
  non-lane windows), not split by stock items. The small-cover fallback removes most of the remaining ones.

Images (tick-matched window shots, `GRID_WINDOW_SHOT_TICKS`, interpolation off; worst 160 px crop vs off, then the
same spot between two identical runs or two "off" runs):

| Shot | variant max / mean in crop | noise at the same spot |
|---|---|---|
| Donington tick 1500, small 32 | 57 / 2.08 | off vs off 34 / 2.07 |
| Donington tick 1500, small 64 | 56 / 2.13 | off vs off 34 / 2.07 |
| Le Mans 24 tick 3000, small 64 | 150 / 1.44 | 150 / 0.71 |
| Le Mans 24 tick 15000, small 64 | 228 / 2.27 | 229 / 1.61 |
| Milan tick 700, small 64 | 112 / 4.13 (frame mean 2.26) | 130 / 3.44 (frame mean 9.88) |
| Milan tick 1300, small 64 | 134 / 4.49 (frame mean 1.80) | 124 / 3.63 (frame mean 10.10) |
| Shibuya tick 2600, small 64 | 198 / 4.47 (frame mean 2.69) | 202 / 3.53 (frame mean 14.08) |

- [O] The worst spot on Donington is the player car's rear-deck reflection, which varies between identical runs by the
  same amount. Distant cars at 64 px show no change by eye (local/perf-l03/crop-x84-race-1500-s64-cars.png).
- [O] Milan and Shibuya (local/perf-l03/crop-x88m-race-*-s64.png): the base is the off frame drawn on the same tick as
  the 64 px frame. The other off run was drawn one tick later, so its "noise" includes one tick of camera motion
  (frame mean 10-14). The worst Milan spot is the player car's rear-window reflection, the worst Shibuya spot the glow
  of distant street lamps; neither difference can be seen side by side. A Shibuya tick-1500 shot was dropped: all off
  frames were drawn at 1501 and the 64 px frame at 1500, so it compares camera positions, not lamps.

In-process A/B frame time (`GRID_LAMP_SPAN_AB=300`, 300-frame halves, the first pair dropped; `lamp_span_stats` is
cumulative per variant, so each window is recovered from consecutive values by `local/perf-l03/abstats.py`):

| Track | Variant | frame ms on / off | windows on | windows off | cover spans on / off |
|---|---|---|---|---|---|
| Donington | merge + small 32 px | 18.78 / 18.77 | 16.7 20.7 18.4 19.4 | 18.3 19.4 18.9 18.5 | 15.3 / 27.6 |
| Donington | merge + small 64 px | 17.95 / 19.00 | | | |
| Le Mans 24 | merge + small 32 px | 20.60 / 24.04 | | | |
| Le Mans 24 | merge + small 64 px | 19.52 / 23.15 (51.2 / 43.2 FPS) | | | |
| Shibuya | merge + small 64 px | 18.11 / 18.66 (12 windows each) | | | |
| Milan | merge + small 64 px | 25.70 / 26.79 (38.9 / 37.3 FPS; 36 paired 60-frame windows) | | | |

- [O] At 32 px, twelve fewer cover spans per frame (about 36 fewer passes, a third of them full screen) give no
  measurable frame-time gain on Donington. The window spread is about ±2 ms, so a gain under about 1 ms would not show.
- [O] At 64 px Le Mans 24 gains about 3.6 ms per frame (43 → 51 FPS): its cars sit far from the camera, so most of
  their covers are small. Donington gains about 1 ms, Shibuya about 0.5 ms (within the window spread).
- [O] Milan: the autopilot wrecks the player's car at tick 1471 in every run (row 414), so a run gives only about
  1,200 frames, two 600-frame prints. The first print of every run showed "on" about 10 ms slower: the A/B starts
  at frame 0, so the heaviest pipeline warm-up frames (1 to 59, up to 1.2 s each) all land in the "on" half; the
  second print already held wreck-replay frames. Other series seeds (1002-1006) wreck at the same tick.
- [O] So `lamp_span_stats` now prints after every on/off pair of halves when `GRID_LAMP_SPAN_AB` is set. Candidate
  build (hz-cut1, 4 Milan runs, `GRID_LAMP_SPAN_AB=60`, the first 2 prints dropped, windows cut at the wreck line;
  `local/fps-cut/pool_ab.py`): 36 paired windows, on 25.70 ms, off 26.79 ms, on - off -1.10 ms, 95 % CI -1.56 to
  -0.63, on faster in 28 of 36 pairs. Dropping 1 or 3 prints instead gives -1.14 and -0.95 ms.
- [I] So the replay's 4.5 ms is not mostly per-span. The fixed per-frame part is the opaque sample backing
  (`opaque_backing.rs`): it redraws the whole opaque and alpha-mask phases twice every frame, once at 1 sample (the
  reference that proves a main pixel is still opaque + paint) and once at 2 samples (the lane data). Priced next with
  `GRID_LAMP_AB_MODE=backing` (measurement only; the off half drops the backing).

Price of the opaque sample backing (`GRID_LAMP_AB_MODE=backing`, measurement build hz-diag1, 300-frame halves): Donington
18.41 ms with the backing, 16.81 ms without (about 1.6 ms); Le Mans 24 22.24 vs 22.83 ms (no gain). The backing is a
separate cut (row 412): dropping it changes the lane data, so it needs a replacement, not a switch.

### Decision

`SMALL_PX` = 64 by default (`GRID_LAMP_SMALL_PX` overrides it; 0 restores the full replay of every cover).

- [O] Cut 1 at 64 px is faster or neutral on every measured track: Le Mans 24 -3.6 ms per frame, Milan -1.1 ms,
  Donington -1.0 ms, Shibuya -0.55 ms (within its window spread). In every tick-matched crop the change is no larger
  than the run-to-run noise and is not visible side by side; the lamp replay and glass look stay on.

Left for later cuts: the opaque backing (row 412), Milan's frame time (row 413) and the bench span there (row 414),
compute passes and copies (row 415), indirect draws and bind-group splits (row 416), `prepare_preprocess_bind_groups`
(row 417).
