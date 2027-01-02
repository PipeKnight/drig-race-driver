# GPU time per pass and the savings plan

Where the graphics card's time goes in a race with the Enhanced look, and what to cut next. It started on 31 December 2026 for Macs, phones and slower desktop cards, which wait for their graphics card.

## How to measure

- `GRID_GPU_PASSES=1` with `GRID_PROFILE_SECONDS=1` prints one `gpu_window` and its `gpu_pass` lines a second. A value is the mean over the frames in which the pass ran, and passes of one name are summed over all cameras.
- Count driving only. The seconds before tick 300 hold the loading and the start; they reach 34 ms and have nothing to do with the race.
- Passes that come and go (`lamp_cover*`) make a group's sum an upper bound. Take totals from `gpu_ms` in `frame_stats`.
- `ssao` does fixed work at a given resolution. If it differs between two runs, the card's clock did too.
- Figures from one card rank the passes for another only roughly: a Mac and a phone shade in tiles.

## Per track

RTX 4000 SFF Ada (70 W), Vulkan, Linux, 1920x1080, Enhanced, SMAA, autopilot, day, GPU ms from tick 300. `Lamps` and `Crowd` draw parts of the scene again for two-sample edges; they run only without temporal smoothing.

| Track | Reflections | Frame, mean | Frame, heaviest second | Main pass | Depth pass | SSAO | Lamps | Crowd | Shadows | SMAA |
|---|---|---|---|---|---|---|---|---|---|---|
| Le Mans | Original | 10.1 | 12.8 | 1.57 | 0.25 | 0.78 | 3.30 | 1.09 | 0.22 | 0.35 |
| Donington | Original | 8.1 | 9.5 | 0.88 | 0.17 | 0.78 | 2.90 | 0.89 | 0.20 | 0.35 |
| Milan | Original | 10.1 | 11.3 | 1.47 | 0.27 | 0.78 | 2.66 | 1.33 | 0.24 | 0.36 |
| Shibuya | Original | 8.5 | 10.0 | 0.95 | 0.31 | 0.78 | 2.45 | 1.16 | 0.00 | 0.36 |

Static reflections, same card, 2 January 2027 (today's trees), before the change below:

| Track | 1080p: frame, mean | Heaviest second | Main pass | SSAO | Lamps | Crowd | 1440p: frame, mean | Heaviest second | Main pass | SSAO | Lamps | Crowd |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| Le Mans | 8.8 | 12.4 | 1.12 | 0.78 | 3.44 | 0.96 | 13.6 | 18.0 | 1.96 | 1.31 | 5.42 | 1.48 |
| Donington | 7.3 | 9.4 | 0.76 | 0.78 | 3.34 | 0.86 | 10.6 | 13.7 | 1.20 | 1.34 | 5.02 | 1.25 |
| Milan | 9.0 | 10.3 | 1.24 | 0.78 | 2.79 | 1.27 | 13.3 | 15.2 | 1.92 | 1.34 | 4.05 | 1.85 |
| Shibuya | 7.6 | 8.7 | 0.89 | 0.78 | 2.62 | 1.12 | 11.2 | 12.8 | 1.37 | 1.34 | 3.68 | 1.63 |

Still to measure, on an RTX 4070: the temporal modes, Original reflections at 1440p, night, and Washington's full table.

## Cut-outs behind the prepass: tried, not kept

Tree crowns, fences and nets are drawn with holes. The depth pass has already found the nearest leaf in every pixel, but the main pass accepts anything at or in front of that depth, so what lies in the holes of nearer leaves is read and thrown away. A patch let the main pass accept only the exact depth.

RTX 4070, 1080p, SMAA, Static, two races a side, in stretches of 250 ticks, corrected for the clock with `ssao`:

| Track | Main pass | Change | Noise between two equal arms |
|---|---|---|---|
| Le Mans | 0.57 ms | -0.02 ± 0.01 | +0.01 |
| Milan | 0.59 ms | -0.02 ± 0.01 | -0.04 |
| Shibuya | 0.38 ms | -0.01 ± 0.00 | -0.01 |
| Washington | 0.55 ms | 0.00 ± 0.00 | -0.01 |
| Donington | 0.37 ms | 0.00 ± 0.00 | 0.00 |

No gain worth a patch of the engine: Vulkan ends a discarded pixel at once, so it costs only its texture reads. Before the trees' new light (row 252) the RTX 4000 SFF Ada had shown -0.14 ± 0.08 ms at Le Mans. The picture was not equal to the bit (at most 44 pixels of a frame by more than 8 of 255), with nothing to see at four times the size.

- **A Mac may differ, not measured.** For Metal the shader translator writes `discard_fragment()`, which does not leave the shader, so the lighting may still run in the holes (row 1098).
- **A phone gains nothing.** Its preset draws no depth pass.
- **Trap.** Both passes of a material must mark the position `@invariant`, or neither. With the mark in the depth pass alone the two depths differ in the last bit, and whole triangles of walls, rails and signs fail even the stock test.

## Lamp and crowd passes

**Who pays.** These passes run in a view without multisampling and without temporal smoothing. Auto picks DLAA on RTX cards and SMAA elsewhere, so every desktop card without DLSS runs them. A Mac on MetalFX Temporal runs neither. With MetalFX Spatial the crowd pass is skipped and the lamps reuse the scene's colour. The phone preset skips the crowd pass, and its lamp pass has no glass spans to draw: one ordinary span a frame, which is the transparent pass itself (`lamp_span_stats` of a phone log, 1 January 2027: `cover_spans=0.00 stock_spans=1.00`). So the phone gains nothing here.

**What they do.** Spectators' edges and the lamp glass need the scene at two samples. `crowd_pairs.rs` draws the scene again at two samples, only where a spectator or the lamp glass reads it, with the depth first. `encoded_lamp_owner.rs` then works through the transparent draws in spans: glass and road markings are blended in the original's 10-bit code (`lamp_cover*`), all else is drawn as usual (`lamp_stock*`).

Original reflections, SMAA, 1080p, mean ms from tick 300:

| Track | Frame | Scene drawn again by the lamp pass | Cover spans (number a second's mean) | Stock span 0 | Other stock spans over 0.1 ms | Small stock spans | Crowd |
|---|---|---|---|---|---|---|---|
| Le Mans | 10.1 | 1.05 | 1.03 (15) | 0.37 | 0.56 | 0.29 | 1.09 |
| Donington | 8.1 | 0.39 | 0.98 (17) | 0.23 | 1.07 | 0.23 | 0.89 |
| Milan | 10.1 | 0.70 | 1.32 (23) | 0.21 | 0.05 | 0.38 | 1.33 |
| Shibuya | 8.5 | 0.37 | 1.44 (27) | 0.23 | 0.00 | 0.41 | 1.16 |

### The crowd pass draws this frame's rectangles (done)

**Fault.** The crowd pass runs first and opened the rectangles the lamp pass had asked for in the *previous* frame, 32 px wider. If this frame needed more, `take_pair` refused, and the lamp pass drew the opaque scene again at two samples, without the depth-first step: in 5 to 35 % of the frames of a race. With no spectator in view the crowd pass did nothing, and the lamp pass drew the scene at one and at two samples.

**Change.** The crowd pass has this frame's spans planned first (`plan_ahead`) and opens exactly their rectangles. The lamp pass takes over that plan, so the planning is done once, as before. With no spectator in view the crowd pass still serves the lamps and leaves out its own draws and the resolve. Where no crowd pass runs, the lamp pass plans for itself. `GRID_LAMP_AHEAD=0` is the old way.

RTX 4070, 1080p, SMAA, Static, two races a side, lamps and crowd together, measured as above:

| Track | Before | Change, mean | Best stretch | All passes, change | Frames refused, before and after |
|---|---|---|---|---|---|
| Le Mans | 1.87 ms | -0.28 ± 0.06 | -1.10 | -0.24 ± 0.07 | 18 %, 0 |
| Washington | 1.76 ms | -0.18 ± 0.02 | -0.36 | -0.15 ± 0.03 | 22 %, 0 |
| Milan | 1.68 ms | -0.15 ± 0.02 | -0.37 | -0.14 ± 0.02 | 13 %, 0 |
| Donington | 1.28 ms | -0.10 ± 0.02 | -0.31 | -0.11 ± 0.02 | 5 %, 0 |
| Shibuya | 1.68 ms | -0.04 ± 0.02 | -0.24 | -0.04 ± 0.02 | 7 %, 0 |

A whole frame takes 3.3 to 4.4 ms on this card. The heaviest stretch at Le Mans falls from 3.0 to 2.0 ms. The slower the card, the more it is: one race a side on the RTX 4000 SFF Ada gave 0.8 ms of the frame at Le Mans and 0.4 ms at Donington.

**Picture.** Equal to the pixel with SMAA in six driving frames at Le Mans (day and night), Donington and Milan (also from the head camera). With a temporal mode the passes do not run.

### The car finish, only for glass that still reads it (tried, not kept)

After a span with car finish, `draw_paint` draws the finish twice more, for the two sample layers (`lamp_finish`, 0.04 to 0.13 ms on the RTX 4070). Limiting that to the pixels a later span reads changed nothing: -0.03 to 0.00 ms, each within two standard errors. Taken out again.

### Next: cheaper cover spans (row 1099)

A sampled span is four passes: two lanes, the centre for its depth, the resolve, the mask of written pixels. The median span costs 0.04 to 0.06 ms at any size, so passes cost here rather than pixels.

- The centre pass of a sampled span binds the full code and mask targets and throws both away. Give it pipelines without colour targets, as `crowd_pairs::depth_variant` does.
- Only then look at the number of spans. Marking spans are most of them at Milan (9 of 17 to 19). Marking and lens spans may not share one today, because markings shift the viewport and write no depth.

**Expected.** 0.1 to 0.4 ms, most at Shibuya and Milan. Equal pictures.

### Not proposed

- Raising the 64 px limit under which glass is blended the plain way, or dropping the two samples: both change the look.
- Scissoring the crowd pass further: row 805 already draws only the pixels that are read.
- Choosing a temporal mode for cards without DLSS: a question of look for the owner, once the table has the temporal column (row 1102).

## Plan

By expected gain on a Mac and a phone; the last column is what a desktop card with SMAA gains.

| # | What | Mac (MetalFX Temporal) | Phone | Desktop card with SMAA |
|---|---|---|---|---|
| 1 | Skip the sun's lighting where a surface faces away or lies in full shadow. Pull request 131 does it for Apple cards; after it lands, measure it elsewhere (row 1101) | in the pull request | to be measured; shadow lookups are about 5 ms there ([ANDROID_GPU.md](ANDROID_GPU.md)) | to be measured |
| 2 | Cut-outs at equal depth (row 1098) | open: the main pass is its largest known part (4.3 to 4.6 ms), and Metal may run on after a discard | none, no depth pass | none, measured |
| 3 | SSAO (row 1100): 0.78 ms at 1080p and 1.3 ms at 1440p on the RTX 4000 SFF Ada, on every track; variants were tried on the Mac before ([GRAPHICS_ARCHITECTURE.md](GRAPHICS_ARCHITECTURE.md)) | open | none | up to 10 % of the frame |
| 4 | Cheaper cover spans (row 1099) | none | none | 0.1 to 0.4 ms, estimated |
