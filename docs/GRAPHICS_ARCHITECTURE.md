# Rendering architecture and frame pacing

Keep scene data resident for as long as it stays valid, and measure each change through to the display. This is a working plan for the raster renderer. The starting point is [G459](../log/G0459.md) and [G460](../log/G0460.md) in [PR 118](https://github.com/PipeKnight/drig-race-driver/pull/118). The measurements below apply to one Apple M4. Other targets need their own controls.

## The target

Sustain 45 FPS with eleven rivals at Enhanced, a 1512×945 scene, MetalFX Spatial and 3024×1890 output. Keep the simulation, visibility, sample pattern, lighting and output quality fixed. Dynamic resolution can hide regressions and stays off during comparisons. Test it separately for the shipping configuration. Follow the [graphics quality contract](GRAPHICS_QUALITY_CONTRACT.md) and the [simulation performance constraints](PERFORMANCE.md).

| Track | Reference FPS | Time per frame | To 45 FPS (22.22 ms) | To 60 FPS (16.67 ms) |
| --- | ---: | ---: | ---: | ---: |
| Donington | 39.74 | 25.16 ms | 2.94 ms | 8.50 ms |
| Istanbul Park | 38.99 | 25.65 ms | 3.43 ms | 8.98 ms |

These are throughput budgets from the G460 instrumented scheduling variant. Stable delivery also requires controlling the slow frames. A short race start cannot establish sustained performance.

## The cost of the new renderer

The track and car data date from 2008. DRIG makes its own choices about how often to transform that data, how many times to draw it and how to composite the result. A 1.43 megapixel scene feeds a 5.72 megapixel output. Cascaded shadows process geometry again. Some transparent materials need ordered reads and writes of the scene. Reconstruction and the native UI still touch output-sized resources. A modern GPU can spend substantial time moving attachments and waiting for dependent passes even with modest triangle counts. Confirm the bottleneck with counters before changing the shading model.

### What can overlap

```text
Main world      fixed ticks -> poses, camera and visibility -> extract N -> start N+1
Render world                                                  prepare N -> queue and sort
                                                              acquire    -> encode -> finish -> submit
GPU             previous submissions in flight .......................... -> execute N
Display         previously queued images ........................................ -> present N
```

This shows dependencies schematically. Acquisition happens in view preparation. Different stages can work on different frames. A wait on the render thread can be harmless for throughput while the GPU drains its queue. The same wait on a worker needed by a simulation join can delay the entire next frame.

In the G460 trace one 19.32 ms car update contained 18.80 ms of drawable acquisition on the same thread. A waiting nested compute scope could pick up Bevy's `prepare_windows`. On macOS [window preparation](../third_party/bevy_render/src/view/window/mod.rs) now runs exclusively on the render schedule thread. Surface creation stays on the main thread. Both scheduler markers matter in Bevy 0.19.1. The exclusive marker alone stalled a dependent non-Send system. Serializing the whole renderer broke window access.

| Three runs per condition | Donington, before → after | Istanbul Park, before → after |
| --- | ---: | ---: |
| Nested waits over 2 ms inside car maps over 3 ms | 207 → 0 | 120 → 0 |
| Fixed phase p99, ms | 21.01 → 6.91 | 18.43 → 5.19 |
| Main frame p99, ms | 44.77 → 39.26 | 42.39 → 40.66 |
| Display interval p99, ms | 37.50 → 33.33 | 37.50 → 37.50 |
| Main intervals at least 50 ms | 1 → 3 | 1 → 0 |
| FPS | 39.74 → 39.74 | 38.52 → 38.99 |

Across both circuits 129 of 130 fixed phases of at least 15 ms contained a nested wait. None of the 8,457 observed display intervals reached 50 ms. The seven long Donington main intervals in G459 predate these probes. Their causes remain unknown. The paired experiment used an exclusive function after acquisition in an instrumented build of `5c8204e3`. The implementation in `c752b3e0` uses equivalent scheduler flags. Keep the two measurements distinct.

### Where to look next

Medians on the G460 scheduling variant. Engine counters cover 54 one-second windows per track. Native timing covers individual frames in the same interval. The rows overlap and must never be added together.

| Measurement | Donington | Istanbul Park |
| --- | ---: | ---: |
| Main work, ms | 7.27 | 8.27 |
| Prepare meshes, ms | 2.10 | 3.47 |
| Prepare resources / bind groups, ms | 1.49 / 1.63 | 1.85 / 1.81 |
| Encode, ms | 2.20 | 2.53 |
| Finish and submit, ms | 4.84 | 5.10 |
| Native drawable wait, ms | 11.34 | 9.83 |
| Drawable ready to largest submission commit, ms | 10.26 | 11.16 |
| GPU span of that submission, ms | 23.73 | 24.69 |
| Drawable ready to display, ms | 49.63 | 49.64 |
| Native command buffers in largest submission | 116 | 121 |
| Visible items / shadow casters | 1,264 / 930 | 1,887 / 544 |
| Sorted transparent draws / estimated pipeline changes | 157 / 124 | 129 / 112 |
| Mesh asset updates per second | 0.5 | 760 |
| Estimated mesh asset uploads, KiB/s | 0.5 | 40,857 |
| Streamed vertices, KiB/s | 49,892 | 63,052 |
| Stream writes per frame | 193 | 184 |

The GPU span includes gaps between command buffers. It cannot establish GPU saturation. Drawable-to-display time excludes input and simulation. The earlier `0d0d3643` FIFO study found that submitted GPU spans overlapped 98.9% and 98.5% of the acquisition wait. Reducing the drawable count from three to two lowered Donington from 38.10 to 22.90 FPS in a pilot. Keep FIFO with frame latency 2. Track latency separately from throughput.

## Implementation sequence

Keep game-specific data in grid-app. Change Bevy where only the scheduler or render context owns a dependency. Touch wgpu only when a trace shows backend work that survives the higher-level change. Maintain one reference path for each experiment and remove unsuccessful variants. Recheck each vendor patch on upgrades.

### Where to change Bevy

The unit of work should be the data that changed. Today a car simulation step, the camera and a visible-cell decision can all trigger preparation in one frame. They have different lifetimes. A moved camera should change a view uniform or a visibility list. It should leave the track vertex buffer alone. A changed pose should touch only that actor's dynamic range, even if a material batch contains many actors.

| Boundary | Responsibility | First evidence needed for a deeper change |
| --- | --- | --- |
| DRIG main world → extract | Publish immutable asset identity, a generation and compact dirty ranges. Retain the simulation as the single owner of poses. | Changed rows and bytes by owner compared with all rows and bytes uploaded |
| DRIG render systems | Keep buffers and bind groups valid while their underlying allocation, layout and view generation stay valid. Build per-view draw lists from resident ranges. | Allocation churn, repeated bindings or repeated visibility work on a long frame |
| Bevy render schedule and context | Express thread affinity and independent command recording. Keep submission order explicit. | A blocked worker or a join on the critical path, as in G460 |
| wgpu and Metal | Handle resource transitions, attachment lifetime and actual command submission. Keep platform-specific code small. | A trace showing redundant native work after the game and render graph have done their part |

For persistent data, extract a snapshot tagged with the route generation and mesh identity. Resolve the current allocation in the render world before applying writes. On a generation mismatch, reject stale writes and republish the complete current state. Never overwrite a range still in flight without the backend's synchronization. Use bounded staging storage and record its high-water mark. Device loss, route reload and replay seek exercise different invalidation paths and all need tests.

A renderer replacement would have to reproduce the ordered glass and lamp semantics, extraction, asset lifetime, shader variants, diagnostics and the other backends. The observed scheduling stall needed a narrow Bevy change. The geometry and scratch experiments can proceed within DRIG. Reconsider a larger fork only if a measured dependency cannot be expressed through these boundaries.

### 1. Separate persistent geometry from per-frame changes

Use a resource lifetime that matches what changes. Track or material changes create geometry. A view change supplies camera data. A simulation tick updates poses. A transition between a distant spectator and a near actor changes coverage. Rebuilding all four categories on each view update multiplies CPU work and transfers.

| Data | Owner and lifetime | Invalidation |
| --- | --- | --- |
| Index order, base UVs, cell membership | Immutable scene geometry | Track reload, mesh replacement or layout change |
| Spectator anchor, dimensions, palette and phase | Instance record per row | Appearance or population change |
| View basis, projection and clock | View uniforms | Camera change, replay seek or animation step |
| Live replacement and authored fade | Per-row state | Near actor enters or leaves, visibility transition |
| Cloth positions, normals and bounds | Simulation pose and dynamic GPU ranges | New pose, restore, detach or reset |

**First change.** [Crowd billboards](../crates/grid-app/src/crowd_billboards.rs) already stream fixed-size cells. Previously every refresh built a temporary list of visible rows, four attribute arrays and six indices per card, then discarded the indices on the streaming path. Iterate the visible rows directly, reuse one system-local set of attribute vectors and build indices at spawn or a topology change. Keep validation outside the [stream lock](../crates/grid-app/src/mesh_stream.rs). If the stream is unavailable the normal mesh asset path still works. A fully replaced cell stays hidden. Partially populated cells retain zero-area padding and their original triangle order. This removes temporary CPU work while preserving the number of GPU bytes.

**Next experiment.** Replace repeated four-vertex expansion with a unit quad and persistent spectator records. In the vertex shader derive the horizontal basis from eye and anchor, including the coincident-eye fallback. Keep the two curved normals, top-only sway, quantized animation clock, palette, sun visibility and authored fade. Keep the conservative cell bounds. Update only changing coverage ranges. Compare streamed bytes, write count, main work, vertex GPU time and silhouettes from chase, reverse and cockpit views. Reject the shader path if it trades CPU time for a slower GPU or changes occupancy during a camera cut. Keep the CPU implementation as a reference until the new path passes.

**Flags.** A separate offscreen `GRID_MESH_UPLOADS=1` run attributed the top 20 Istanbul mesh asset groups in its final window to flag fronts and backs. Crowd cells led the separate vertex stream on both tracks. Use those runs for attribution only. [Cloth publication](../crates/grid-app/src/route_cloth_cache/prepared.rs) checks both bindings and updates normals and batch bounds. First measure how many poses and spans change. Then try one dynamic position range and distinct side normals, immutable UVs and index lists. Preserve mirrored winding, static members of mixed batches, shadow draws and restore semantics. Coalesce only contiguous dirty spans in the same live allocation. Clear cached offsets on relocation or asset replacement. [F1494](../log/F1494.md) reduced preparation time by streaming flags with flat FPS. A new experiment must also measure actual presentation.

#### Streaming flag poses after F1562

[Main change F1562](../log/F1562.md) streams the edited vertex span and avoids a mesh asset event. Compare `GRID_CLOTH_STREAM=0` with the normal path. Use the same executable for both. Rounds 22 and 23 use a different main revision from the scheduling studies below (`2e9793af` with the G463 selection, arm64 SHA-256 `11ecb2a382e4359e32546bee6d6a80bdc77848aba2d3356d117dc7d6ed057cc1`). That revision also changes AI and paint. Both final pose hashes changed across revisions and matched within each circuit in this series. Compare only within the new series.

| Circuit | Round 22, old → streamed FPS | Round 23, old → streamed FPS | Full mesh updates/s, medians | Streamed + split FPS, round 23 |
| --- | ---: | ---: | ---: | ---: |
| Donington | 39.33 → 39.42 | 39.51 → 39.69 | 0 → 0 in both | 39.66 |
| Istanbul Park | 39.69 → 39.35 | 38.94 → 38.37 | 779 → 0 and 768 → 0 | 38.75 |

On Istanbul the two runs with streaming reduced main time from 7.51 to 7.08 ms and 7.51 to 7.30 ms. Full mesh traffic fell from about 41,000 KiB/s to zero at the median. Dynamic vertex traffic continued at about 66,000 KiB/s, up from 63,500. Stream writes rose from about 184 to 214–218 per main frame. Drawable waits increased from 8.95 to 10.88 ms and 9.21 to 10.95 ms. The two FPS deltas were negative. On Donington, which had no comparable full-mesh load, one legacy run had a main median of 11.01 ms vs 6.84 ms in the other. Avoid inferring a general slowdown from two pairs. Keep main's cloth behavior. Before changing it on Metal, compare write counts, bytes, GPU copy time and display intervals when coalescing adjacent dirty spans in the same allocation. Do not copy untouched vertices across overlapping updates or merge across a draw boundary.


#### Crowd experiment on 17 December 2026

Compared `c752b3e0` with only the crowd change before integrating `main` at `1ff73909`. The two release executables used the same locked toolchain. Two fullscreen pairs per track, A/B/B/A on Donington and B/A/A/B on Istanbul Park. All eight runs completed with 18 accepted windows, the same player pose per track and no reported focus or GPU sample errors. Startup and the separate image captures are excluded. The main work column averages each run's median `main_ms`. This counter includes other update work.

| Circuit | Reference FPS | Candidate FPS | Main work before → after | Main hitches ≥50 ms |
| --- | ---: | ---: | ---: | ---: |
| Donington | 40.67, 39.78 | 39.72, 40.02 | 7.40 → 6.93 ms | 0 → 1 |
| Istanbul Park | 38.81, 37.37 | 38.44, 37.84 | 8.19 → 7.70 ms | 0 → 0 |

All four pairs showed lower main work. FPS changed by −0.36 and +0.05 respectively, with both signs within each track. These short runs support a CPU allocation improvement. They do not establish better throughput or pacing. The 58.37 ms Donington main interval included 27.09 ms inside the main schedule and 31.28 ms outside it. This comparison did not collect drawable timestamps.

A local optimized Rust probe compared the two geometry loops with 4, 16, 64 and 256 synthetic rows per cell. It omitted every seventh row, padded the cell, reused a warmed batch in the candidate and counted allocations and reallocations over 1,000 updates per size. The old loop averaged 16, 28, 40 and 52 calls respectively. The new loop had zero at each size. This excludes layout lookup, omitted actor bookkeeping, GPU packing and submission. A regression test compares the packed bytes with the mesh representation after an invalid view, fading, partial coverage and padding. No shader or draw order change is involved. At tick 1100, the HUD-free 1512×945 offscreen PNG files matched byte for byte within each track. This samples one frame per track at a virtual 40 FPS. It cannot verify all camera transitions.

### 2. Bound the scratch area for lamps and glass

This is the first GPU experiment. [Encoded optics](../crates/grid-app/src/car_reflection_overlay/encoded_lamp_owner.rs) limits transfer fragments with scissors and preserves ordered cover draws. Its two-sample scratch resources still cover the whole scene. RGB10A2, R8 and depth32 have a nominal footprint of `1512 × 945 × 2 × (4 + 1 + 4)` bytes, about 24.5 MiB. That describes capacity. Only hardware counters can establish per-pass traffic.

**Measurement in G461.** In a developer build set `GRID_LAMP_AREAS=1` for one run and leave it off for timing. Each successful optical replay emits `lamp_lane_areas`. For the desired tick range and variant, sum each column before dividing. Count each two-sample cover group once, regardless of how many transfers read the same pixels.

| Field | Meaning |
| --- | --- |
| `groups`, `full`, `pairs` | Sampled groups, those using the whole view, and those split across two non-overlapping rectangles |
| `target_px` | Full view pixels summed over sampled groups |
| `bounds_px` | Pixels in one bounding rectangle per group, including any gap between separated cars |
| `transfer_px` | Pixels actually covered by the transfer scissors, excluding that gap |

Use `sum(bounds_px) / sum(target_px)` for the ideal fraction of the existing extent needed by one compact target per group, before alignment. Use `sum(transfer_px) / sum(target_px)` to measure the current scissor footprint. Omit ratios when the denominator is zero. Neither ratio estimates the percentage of GPU time saved. The centre pass, clears, loads, stores and repeated reads have different costs. With `GRID_GPU_PASSES=1`, [F1539](../log/F1539.md) also times spans. When a resolve absorbs the next stock range on scaled Metal views, its cover timer includes both operations and the consumed stock index is skipped.

1. Correlate area, group count and pass boundaries with GPU timestamps and attachment loads and stores in a Metal capture. Skip resizing if most groups already cover most of the view.
2. Allocate reusable scratch targets in a few size classes. Map scene coordinates to a padded, aligned local rectangle, and use the inverse mapping for every depth read, seed and composite. Keep screen-space sampling positions, MSAA lanes, decal ordering and alpha masks. Use the existing full target for invalid bounds, near-plane crossings or unsupported views.
3. Check overlapping headlights, glass edges and reflections at night, at the edge of the screen and after a camera switch. Test scene resizes and split groups. Only discard attachments after their last consumer. Try a Metal-specific tile-local implementation only if stores dominate after these changes.

#### First area measurements after integrating main

One diagnostic fullscreen run per circuit at `1ff73909` plus the PR changes, same race settings and tick interval as above. Both completed. These runs enable both probes and have different final poses from the earlier build. Keep their results separate from the crowd A/B test. The denominator for the overall ratios is all full-size sampled groups in the interval. Per-frame percentiles use the ratio of summed bounding pixels to target pixels in each replay frame.

| Track | Replay frames | Sampled groups | Full / split groups | Overall bounds / transfers | Per-frame bounds p50 / p95 / p99 |
| --- | ---: | ---: | ---: | ---: | ---: |
| Donington | 711 | 2,333 | 43 / 2 | 3.988% / 3.983% | 2.12% / 9.24% / 57.75% |
| Istanbul Park | 683 | 2,065 | 42 / 0 | 4.502% / 4.502% | 2.38% / 9.47% / 55.26% |

The extra split removed little area in these samples. Prioritize a single compact bounding rectangle per group with a full-size fallback. Full spans occurred in 21 Donington and 16 Istanbul replay frames. Inspect these outliers for missing bounds and camera-plane crossings before reducing a margin. Measure width and height distributions separately before picking size classes. Peak memory can rise if all classes coexist with the full-size fallback.

The Bevy per-pass rows for lamps all reported `gpu_ms=0.000` on this Metal device even with timestamp support reported. Treat them as unavailable. The application frame markers were active. The next timing check should bracket the entire group with supported GPU queries and validate a nonzero result against a Metal capture. Do that before inferring any speedup from area.

### Optical replay results on the M4

[G462](../log/G0462.md) used the same race and timing protocol as G461 with a local switchable release build based on `f4a2bd2d`. Each cell below represents one run, 18 stats windows. The ordinary frame markers stayed on. The extra pass and area probes stayed off. Donington ran reference, both, depth, compact. Istanbul Park reversed that order. The two bypass runs came last. Each circuit had a consistent final player pose across all five runs. No measured window reported a focus or GPU sample error.

| Local experiment | Donington FPS | Istanbul Park FPS |
| --- | ---: | ---: |
| Reference | 40.27 | 39.44 |
| Centre depth in the resolve pass | 39.44 | 39.16 |
| Smaller two-sample attachments | 39.83 | 39.34 |
| Both | 39.76 | 39.74 |
| Diagnostic only, bypass encoded replay | 42.14 | 40.90 |

The first Donington reference recorded two main intervals over 50 ms (124.13 and 65.17 ms). The remaining nine runs recorded none in the selected interval. The first launch also spent seconds compiling Metal pipelines before racing. Window management, browser and storage processes were active on AC power. No thermal warnings were reported. These are screening observations. Neither optical change showed enough consistent gain to promote. Skipping the replay changes how glass, lamps and markings blend. Its observed 1.10 and 0.90 ms reductions include secondary effects on other passes. At the reference rates, reaching 45 FPS requires 2.61 and 3.14 ms respectively.

Two separate diagnostic runs per circuit compared reference and depth fusion. For each non-decal two-sample group the candidate replayed centre depth in the resolve pass, preserving the original depth test and fragment discard. The reference averaged 3.42 and 2.97 standalone centre passes per replay frame. Fusion removed them all in these samples. Of the reference group rectangles, 2,035/2,165 and 1,688/1,831 fit inside a 752×472 target at (376, 354) with a two-pixel inset. The local prototype remapped clip coordinates and source and resolve reads. It retained the full allocation for outliers and added memory for the smaller target.

**Counter caveat.** Per-pass timestamp pairs were nonzero and ordered across 636 and 607 Donington replay frames and 622 and 656 Istanbul frames. Adding their durations produced median sums of 84.05 and 80.18 ms on Donington and 72.99 and 62.59 ms on Istanbul, much longer than an entire frame. These intervals overlap and the extra queries perturb the workload. Use them to verify which passes ran. Use wall time and actual presentation intervals to decide whether to keep a change.

**Visual controls.** Captured two reference runs and the combined change at ticks 425, 660 and 895 on each track at 3024×1890 with the FPS overlay off, one tick per frame and interpolation off. All 18 frames reported the requested draw tick and alpha 1. At Istanbul tick 425, 5,834 of 5,901 pixels with a channel delta above 25/255 fell in the flag region (x 490–1023, y 0–429). None fell in the player region (x 950–2069, y 940–1779). The two reference runs had no such differences at this tick but differed elsewhere, including 2,352 pixels at Donington tick 660. Cloth animation can vary with the number of rendered frames before the start. Treat the results as limited evidence. The offscreen check selected a different target format and did not exercise this branch.

### 3. Shorten the CPU dependency before submission

In the earlier FIFO study [PendingCommandBuffers::take](../third_party/bevy_render/src/renderer/render_context.rs) occupied about 4.86 ms on each circuit. The queue call took 0.61 ms, including the native commits. The render context already finishes multiple deferred encoders in parallel and preserves order. Its remaining encoder list is drained separately. A slow encoder or a long serial tail can determine the join time.

- Record encoder ID, pass family, item count, ready time, finish start/end, worker, join time and submission position. Count state changes per encoder. Correlate with GPU idle gaps. Use bounded buffers and flush after the run.
- If one encoder dominates, start finishing independent shadow commands while the main view is still being recorded. Preserve resource dependencies, transitions, query resets and submit order. Avoid splitting passes that would introduce extra attachment stores.
- Reject a shorter finish that simply lengthens acquisition or worsens display p99. Keep unrelated compute work parallel. Do not move surface creation off the main thread.

#### Splitting the view and presenting the UI on Metal

**Current status.** Spatial splits are opt-in in developer builds with `GRID_METAL_SPLIT=1`. Packed Temporal now splits [before cockpit transparency](#istanbul-park-frame-delivery-with-temporal) by default. The UI uses the ordinary Bevy path. The following description and historical switches refer to the experiment in [56c95720](https://github.com/PipeKnight/drig-race-driver/commit/56c95720d8e93136cbcee5512016dc3992bcb330). See [the isolation results](#isolating-the-changes-and-the-enhanced-effects) for the decision.

The main view is one unusually large unit of work. In a Donington control, the median finish durations of eight deferred encoders in submission order were 0.18, 0.14, 0.09, 0.04, 0.15, **4.34**, 0.18 and 0.02 ms. The median time to finish all of them was 4.37 ms. Extra workers alone cannot divide the sixth encoder.

1. On a supported Spatial view, [frame markers](../crates/grid-app/src/frame_split.rs) split the shared encoder before opaque draws, before transparency and after the main pass. These schedule edges exist even with the FPS counter hidden. [ViewEncoder](../third_party/bevy_render/src/renderer/render_context.rs) moves only the open prefix into the ordered list. Bevy finishes those prefixes concurrently and submits in the same order. No new render passes, early submits or GPU waits. Native and temporal views keep the old schedule. Serial finishing and inactive view encoders ignore a split.
2. On the [dedicated display camera](../crates/grid-app/src/render_scale.rs), the UI already includes the reconstructed scene as its bottom layer. Draw that layer and the HUD to the final, format-matched sRGB output. Omit the empty 2D transparency pass and the redundant 3024×1890 final blit. A clear still runs if the UI has nothing to present. The opt-in is for a full-window UI-only view without post effects. Incompatible outputs, blended or later cameras, storage use, viewports, MSAA and HDR retain intermediate rendering. No claim of reduced allocation, since the fallback textures are still prepared.
3. For the control in a developer build set both `GRID_METAL_SPLIT=0` and `GRID_METAL_DIRECT_DISPLAY=0`. Remove just one to isolate it. Remove both for the candidate. Confirm the Spatial input/output sizes, `metal_display direct=true` and the change in `enc_cbs` on the same scene. Do not compare the Bevy encoder count directly with the native command buffer count.

**Paired results.** Same hardware and settings as the optical study. A local instrumented binary included encoder, submission and presentation clocks. Three pairs per circuit, reversing the order in the middle pair. Game FPS uses counted frames over elapsed time within the selected windows. Display FPS uses consecutive valid Metal presentation timestamps. The last two columns list per-run display p99 values.

| Track | Game FPS, control → both | Savings per pair, ms/frame | Mean display FPS | Control p99, ms | Both p99, ms |
| --- | --- | --- | --- | --- | --- |
| Donington | 39.86 → 41.42, 39.60 → 40.48, 39.04 → 40.32 | 0.94, 0.55, 0.81 | 39.51 → 40.72 | 33.33, 33.33, 41.67 | 33.33, 33.33, 33.33 |
| Istanbul Park | 38.84 → 38.97, 38.82 → 39.46, 39.04 → 39.57 | 0.09, 0.42, 0.34 | 39.10 → 39.54 | 37.50, 37.50, 37.50 | 41.67, 33.33, 33.33 |

| Mean of per-run medians, ms | Donington, control → both | Istanbul Park, control → both |
| --- | ---: | ---: |
| Finish including the worker join | 4.34 → 2.42 | 4.36 → 2.32 |
| Sum of overlapping finish durations | 5.27 → 5.92 | 5.22 → 5.86 |
| Drawable acquisition | 11.14 → 12.89 | 9.86 → 11.29 |
| Drawable ready to largest submission commit | 10.40 → 8.46 | 11.36 → 9.37 |
| Largest submission GPU span | 23.79 → 22.80 | 24.79 → 24.40 |
| Drawable ready to presentation | 55.02 → 54.98 | 49.65 → 49.64 |

Parallel work shortened the CPU dependency by about 2 ms, but total worker time rose and the next acquisition took longer. Donington improved by 0.77 ms per frame on average. Istanbul improved by 0.28 ms and one display p99 got worse. Its mean per-run p99 from drawable ready to presentation rose from 62.16 to 63.36 ms. That interval excludes simulation and input. Donington recorded two displayed intervals of at least 50 ms on control and zero with both changes. Istanbul recorded zero in both arms. These are short race starts. At the observed mean game rates of 40.74 and 39.33 FPS, a further 2.33 and 3.20 ms/frame would be needed for 45 FPS.

**Controls and exclusions.** The split alone gave 40.87 and 40.11 FPS in the first two Donington comparisons. Adding direct output gave 41.42 and 40.48. The result supports the combination. It does not isolate a repeatable gain from direct output alone. A separate transient two-sample resolve experiment with both changes ran at 33.74 and 33.60 FPS under variable load. It stays out. Excluded three Istanbul pairs from the comparison. Two controls reached only 30.10 and 32.67 FPS with 50 and 37 main hitches. In the latter run other processes used a median 250% CPU and memory compression was active, with no swap-in or swap-out delta in the sampled race interval. One other candidate lost focus for 473 frames. Keep the slow runs for workload analysis. The accepted pairs were Donington 3–5 and Istanbul 6–8. Later runs required three quiet samples before launch. The monitor recorded background load every 1.5 s in round 4 and later. No system settings or other processes were changed.

**Image checks.** Compared the split alone and the combination with the same six fullscreen reference frames used above. Minimum mean 8×8 block luminance SSIM for the split was 0.99873 overall and 0.99992 in the player region (x 1100–1899, y 1000–1649). The combination scored at least 0.99385 and 0.99537 respectively. At Donington tick 895, direct presentation changed many pixels by small amounts, averaging 0.37 levels per channel on the 0–255 scale. Treat the two output paths as visually similar in these samples. They are not bit-identical. Check additional skies, cameras, overlays, resize and monitor changes before generalizing.

#### Release controls with the wgpu usage-scope change

All pairs include [F1557](../log/F1557.md) from `4bfdc687` in both arms. Rounds 11–13 used arm64 release SHA-256 `a8a062ee43858b77817183712c19783775050ac284531674cdf40a4e7d9a3ac0`. Cargo relinked the application during the integration test build with different Bevy and wgpu dependency fingerprints. Rounds 14–20 used SHA-256 `19712d9fde14ce071f5f26bb682c971d500890128d6d4e1fec1dc84a3c2641e6`. Each pair used a single binary. With both switches off the median encoder count was 9. With both changes active it was 12 and the log confirmed direct sRGB output. These runs use ordinary frame statistics, without the local native presentation hooks. Three AC pairs per track (11, 12 and 14) included both run orders. Each completed run had 18 selected windows, matching final poses within each circuit, focus and valid GPU samples. An interrupted Donington run was discarded before analysis.

| Circuit | AC pair 1, FPS | AC pair 2, FPS | AC pair 3, FPS | Main intervals ≥50 ms across AC pairs |
| --- | ---: | ---: | ---: | ---: |
| Donington | 40.70 → 41.30 | 39.44 → 40.34 | 40.73 → 40.96 | 1 → 0 |
| Istanbul Park | 39.61 → 39.39 | 39.26 → 39.72 | 39.45 → 39.44 | 1 → 6 |

Unweighted means of per-run medians for finish plus submit fell from 4.36 to 2.91 ms on Donington and 4.66 to 2.96 ms on Istanbul. Acquisition increased from 11.91 to 12.95 ms and 9.05 to 11.09 ms respectively. Mean game rates were 40.29 → 40.87 and 39.44 → 39.52 FPS. The Istanbul results show why a faster submit alone is insufficient. Five of six long main intervals coincided with 26.7–33.3 ms in acquisition. The 75.27 ms outlier included several slow stages. These are main-loop intervals, not observed display intervals. The AC samples alone do not meet the 0.5 ms adoption threshold. Isolate the two changes before treating this combination as ready for general use.

Pair 13 started on battery with Low Power Mode off. Donington reached 41.41 → 42.41 FPS (one long main interval → zero). Istanbul reached 41.18 → 40.80 (zero → one). macOS recorded AC power four seconds before the end of the last run, so the pair is separate from the AC series. The earlier controls on `441a2324` (40.59 → 41.18 and 39.30 → 40.20 FPS) also stay separate.

#### Isolating the changes and the Enhanced effects

[Experiment G463](../log/G0463.md) used the second executable above, on AC power. Both experimental paths were switchable in `56c95720`. Same input, timing window and quality settings as the previous tests. In round 15 the four conditions ran in opposite order on the two circuits. Each cell below is one run.

| Circuit | Original | Split only | Direct only | Both |
| --- | ---: | ---: | ---: | ---: |
| Donington | 39.70 | 40.45 | 40.64 | 40.27 |
| Istanbul Park | 39.19 | 40.41 | 39.45 | 39.10 |

Direct output alone showed some promise in this one comparison. Both changes together had one long main interval on Donington and two on Istanbul. None of the other variants in round 15 logged one. This sample cannot identify the cause. The direct path also changes the final image slightly and needs special handling for window formats, clears and multiple views. Remove it pending stronger evidence.

| Split only vs original | Paired FPS deltas, rounds 15–17 | Mean FPS | Finish + submit, ms | Acquisition, ms | Main intervals ≥50 ms |
| --- | --- | ---: | ---: | ---: | ---: |
| Donington | +0.75, +0.04, +0.14 | 40.42 → 40.73 | 4.40 → 2.84 | 12.00 → 13.36 | 0 → 0 |
| Istanbul Park | +1.22, +0.18, −0.33 | 39.61 → 39.96 | 4.80 → 2.93 | 8.49 → 10.65 | 3 → 2 |

The reduction in finish time was repeatable. Throughput only improved by about 0.19 and 0.22 ms per frame respectively, below the 0.5 ms target. Retain the split as a developer experiment (`GRID_METAL_SPLIT=1`) for future work with heavier command streams. Normal Spatial keeps the shared encoder and the standard UI path.

**Effect costs.** Round 20 disabled each effect in turn with both scheduling experiments off. Run order was reversed on Istanbul. The launcher settings and installed app were untouched. These one-run diagnostics change the picture. They bound the opportunity only approximately because switching an effect can also change the prepass, bindings, scheduling and bandwidth.

| Circuit | Enhanced | `--ao off` | `--aa off` | Both off |
| --- | ---: | ---: | ---: | ---: |
| Donington | 40.92 | 42.72 | 41.10 | 43.43 |
| Istanbul Park | 40.04 | 41.75 | 40.06 | 42.05 |

Disabling SSAO saved approximately 1.03 and 1.02 ms per frame. Removing SMAA Ultra alone saved 0.11 and 0.01 ms. Even with both disabled these runs did not reach 45 FPS. Keep both enabled. Investigate geometry and cascades alongside pixel costs.

**SSAO prototype.** In round 21 the same local build (`95d8144984a4`) selected a shorter inverse-projection multiplication only for a non-jittered view with the exact sparse matrix pattern and wrote full visibility at zero depth after generating the denoiser edge mask. Kept all 18 depth samples on geometry. One pair per circuit gave 40.75 → 41.07 FPS on Donington and 39.75 → 40.05 FPS on Istanbul. Both differences were about 0.19 ms/frame. The gain was below the threshold even before checking sky edges or denoiser artifacts. The shader change stays out of the PR.

### 4. Queue visible world batches once per view

In an older isolation test on `62617f14`, removing rival opaque geometry barely moved FPS. Removing world geometry and its casters improved FPS by roughly 18–21% while changing depth and overdraw. This cannot predict the gain from culling. On Donington, removing most environment casters dropped shadow groups from 201.5 to 15 but FPS only went from 33.62 to 34.06.

Build immutable draw ranges by material and visibility cell at route load. Cull cells conservatively before queueing items. Keep independent visibility sets for the main camera and each shadow cascade. A hidden object can still cast a visible shadow. Separate breakable props, animated trees and damage. Invalidate bounds on motion or destruction. Test camera cuts, mirrors, distant fences and low sun before considering depth caching. Monitor submitted triangles, overdraw and CPU queue time together. Leave opponent LOD thresholds intact.

#### World visibility and atmospheric work on M4

[G464](../log/G0464.md) used the same circuits and quality settings as G463, with main through F1565. The first screen used a single arm64 release executable (`2573c1d62bae`). Each cell represents one run. Compare the start and end controls to gauge drift.

| Change | Donington FPS | Istanbul Park FPS |
| --- | ---: | ---: |
| Initial control | 40.52 | 38.93 |
| Check each static batch against its constituent bounds | 39.20 | 38.76 |
| Add projected receiver bounds to world cascade culling | 40.23 | 38.65 |
| Reuse stationary atmosphere LUTs and omit unused aerial volume | 38.80 | 38.83 |
| All three | 40.86 | 39.30 |
| Culling cascades and preparing the LUTs before the depth pass | 39.28 | 38.09 |
| End control | 39.38 | 39.01 |

The combined runs removed fewer than four main-view batches per sampled frame on average. The median visible caster count fell from 936 to 604 on Donington and from 540 to 400 on Istanbul Park. Both static LUTs hit the cache in every sampled frame of the combined run. The three changes together saved only 0.21 and 0.24 ms relative to the initial controls. Keep the existing paths. A reduction in caster count does not measure the cost of filtering shadows on the receiving pixels.

#### Fixed shadow tap indices on macOS Metal

Filtering the shadows on the receiving pixels gave the largest gain in this series. The two inner WGSL loops index constant arrays with a loop variable. On macOS Metal, generate the same additions with literal indices at shader setup. Keep the centre sample, seven further car taps, four world taps and the outer 3×3 weighted filter. This preserves sampling order, offsets, bias, map sizes and the overlap between cascades. The shader still takes 72 car comparisons and 36 world comparisons where the full filter applies. The measurements isolate the source change. They do not establish which instruction the driver optimizes.

Screening on `b946c8516429` gave 42.14 / 42.01 FPS (Donington / Istanbul Park) for expanding both loops and sharing the centre read. Adding all three changes above gave 41.71 / 41.24. On `ce17505c4bfd`, sharing just the centre gave 39.84 / 39.65. Expanding just the inner loops gave 43.04 / 41.47, or 43.09 / 41.58 with centre sharing too. Keep only the inner expansion. The first new shader variants spent 66–76 s warming pipelines on their first circuit. There was no matched cold baseline. Do not compare those times to warm controls.

Three paired starts per circuit used one release binary (`6e17381a9879316c1dbd6b7ad42a1ff6300a9539a109d42982412e7f80cc970d`, main through F1566). Set `GRID_METAL_SHADOW_TAPS=0` for the developer control and unset it for the default. Check `shadow_layout patched=true` and `fixed_taps=false` or `true`. Other backends retain the loops. Same M4 protocol below, on AC, Enhanced with SSAO and SMAA, 1512×945 to 3024×1890 MetalFX Spatial. The second pair reversed the order. The first and third ran the control first on Donington and last on Istanbul Park. All 12 runs matched the final pose per circuit, had 18 selected windows and reported no lost or invalid GPU samples or focus changes in those windows. The median background CPU load per run ranged from 77 to 88 percent of one core. No swap-outs were observed in the sampled intervals.

| Circuit | Pair 1 FPS | Pair 2 FPS | Pair 3 FPS | Mean FPS | Frame time saved per pair, ms |
| --- | ---: | ---: | ---: | ---: | ---: |
| Donington | 40.60 → 42.67 | 39.61 → 41.72 | 39.96 → 42.70 | 40.06 → 42.36 | 1.19, 1.28, 1.61 |
| Istanbul Park | 38.60 → 41.32 | 38.72 → 41.11 | 39.59 → 41.73 | 38.97 → 41.39 | 1.70, 1.50, 1.29 |

Mean frame savings from unrounded run rates were 1.36 and 1.50 ms. Main intervals of at least 50 ms went from three to two and zero to zero. Mean run medians of the engine's one-second p99 went from 33.73 to 33.90 and 34.35 to 34.19 ms respectively. The slight movements go both ways. These counters do not measure display latency. Warm pipeline preparation took 4.70–4.98 s across both arms.

Compared fullscreen captures with the FPS overlay off at ticks 425, 660 and 895 and interpolation 1.0. Across the first six comparisons, 8×8 luminance SSIM ranged from 0.99183 to 0.99994. The largest localized differences involved moving flags. Repeating the control also changed the flags. Donington tick 425 had a broader low-level difference (mean absolute channel difference 0.53 on a 0–255 scale). A repeat with the fixed indices gave 0.99998 SSIM against the initial control. No visible loss in the sampled shadows, car edges or smoke. These samples do not cover every camera or lighting condition. With a separate executable path, the first Donington captures took 68.06 s for the loop shader and 56.83 s for the fixed indices to warm up. The runs shared the driver cache, so these are observations only.

The mean remaining gap to 45 FPS is 1.39 ms on Donington and 1.94 ms on Istanbul Park. Next isolate duplicate receiver filtering where the track material evaluates both the source specular lobe and Bevy lighting. Verify the light, receiver position, normal, bias and pixel coordinates agree before sharing a result. Test an extended race and native presentation tails before inferring sustained performance.

#### Skip replaced road lighting on macOS

[G465](../log/G0465.md) found two lighting evaluations in the forward track shader. With full infield weight and positive haze density, the authored branch replaces all of the ordinary RGB. The only surviving component is the opaque alpha, which Bevy copies from the base colour. Skip the ordinary specular lobe and PBR lighting in this case on macOS. Keep the authored sun, shadow, specular, contact, skid marks, haze and post-processing. Blended lighting, zero haze, the separate reflective path and the deferred prepass keep their original evaluation.

**Screening.** On top of `ddf6a66a`, three pairs on each circuit saved 0.96 / 1.12 ms (Donington / Istanbul Park). Checked shadow reuse within a fragment, expanding the Day kernel, guarding tree shadow work, a dedicated daylight pipeline, a single-channel Day mask and separating window depth. Tried combinations with the road change. The best single combination with specialization, mask and depth gave 45.01 / 44.04 FPS versus 44.85 / 43.59 for road alone in that round. The extra changes did not clear the 0.5 ms gate. Excluded an unfocused mask test. Removed all these probes.

**Release controls.** M4, arm64, macOS 15.7.7, main through `85899d17`, binary SHA-256 `90f620270dded3c38cacd7a44f85e98bc7ceabbe3f2cdb70dd650daa58963272`. Use the protocol below, Enhanced, SSAO, SMAA Ultra, 1512×945 to 3024×1890. Set `GRID_METAL_ROAD_LIGHT=0` in a developer build for the reference. The candidate uses the default. Keep fixed shadow taps on for both. The first Donington pair spanned a power source change (44.31 → 46.15 FPS), so we replaced it with a fourth pair. Each retained short pair ran on the same power source within the pair, two Donington pairs and three Istanbul pairs on battery and one Donington pair on AC. Median background CPU per run was 63.5–87.4% of one core. No thermal warning was reported. Each pair finished at the same player pose with focus and valid GPU markers.

| Circuit | Pair 1 FPS | Pair 2 FPS | Pair 3 FPS | Mean FPS | Frame time saved per pair, ms |
| --- | ---: | ---: | ---: | ---: | ---: |
| Donington | 42.81 → 45.18 | 43.47 → 45.57 | 43.19 → 44.77 | 43.16 → 45.17 | 1.23, 1.06, 0.82 |
| Istanbul Park | 42.90 → 44.79 | 42.98 → 44.23 | 42.75 → 44.38 | 42.87 → 44.47 | 0.99, 0.66, 0.86 |

Mean frame time fell by 1.03 / 0.835 ms. Mean run medians of one-second engine p99 moved from 33.78 to 33.36 ms and 33.87 to 34.09 ms. Main intervals ≥50 ms went from 0 to 1 and 1 to 0. The separate `GRID_PRESENT_TRACE=1` runs matched consecutive frame IDs with no gaps. For Donington, p95/p99 between `present_done` events went from 31.69/34.22 to 31.06/34.22 ms. Across two Istanbul pairs, p99 went from 34.71/34.74 to 34.34/34.38 ms and intervals over 33.333 ms from 80 of 1,513 to 55 of 1,573. The longest Istanbul interval rose from 36.02 to 37.83 ms. These are swap-chain handoffs. Actual display timestamps were unavailable.

**Longer races.** In 5,400-tick pairs, using the 78 windows from tick 500 onward, Donington improved from 42.07 to 44.51 FPS and Istanbul from 42.88 to 44.18. Windows at or above 45 FPS went from 3 to 33 and from 3 to 23. Engine p99 medians moved from 34.05 to 33.63 ms and 33.81 to 34.27 ms. Main intervals ≥50 ms went from 2 to 3 and 0 to 1. Donington crossed from battery to AC. Istanbul used AC. Excluded two earlier Istanbul pairs, one with background indexing at roughly 295% versus 83% total other CPU, the other with 114 unfocused frames. These are throughput gains with occasional long frames remaining.

**Interaction with G464.** One additional AC run per cell on the same executable. To restore dynamic indexing set `GRID_METAL_SHADOW_TAPS=0`. Run the table left to right on Donington and right to left on Istanbul. The combined improvement over both switches off was 10.7% / 10.2% in this screen. Use the paired results above to estimate the incremental road gain.

| Circuit | Both off | Fixed taps only | Road only | Both on |
| --- | ---: | ---: | ---: | ---: |
| Donington | 40.59 | 43.11 | 43.34 | 44.91 |
| Istanbul Park | 39.60 | 41.94 | 42.04 | 43.63 |

**Image check.** Compared three fullscreen captures per circuit at ticks 425, 660 and 895 against both the candidate and a second reference run. Interpolation was pinned, the FPS overlay was off and the race HUD remained visible. Full-frame 8×8 luminance SSIM ranged from 0.99517 to 0.99999 for the change and 0.99504 to 0.99998 for the repeat. Moving flags differed in both comparisons. No visible loss on the sampled surface, shadows, smoke or vehicle edges. This check covers the sampled views on Metal only.

**Next experiment.** Split each longer candidate run at 45 FPS. In slower windows, median queued transparent items (`d_transp`) rose from 251 to 337 and 232 to 300. After batching, median draw counts (`t_draws`) rose from 115 to 166 and 120 to 148. The corresponding GPU marker rose from 0.73 to 2.60 ms and 0.71 to 1.21 ms. Visibility and shadow work also rose, while median acquire fell on both circuits. These are correlated counters and the Metal marker scopes can overlap.

Two separate `GRID_TRN_DUMP=1` runs after test relinking (binary `08c35003ff7a`, 11 blocks of 300 frames per circuit ending in the selected interval) averaged 102.9 of 144.0 and 99.3 of 133.3 draws for car reflection overlays. These are command shares. Measure their cost separately. Bevy already batches consecutive compatible mesh items. Check which pipeline variants, material groups and vertex buffer changes break those batches before trying a shared buffer or a common pipeline. Preserve depth and blend state and the order of glass, decals, smoke and headlights.

#### Direct draws and empty compute buffers on macOS

[G466](../log/G0466.md) uses the M4 protocol below, on AC power, with main through F1567 and the road and shadow changes enabled on both sides. A switchable release build (`99907b062e5f8b6bf6a75cb2d68b267841320c566c7a0c3755ca62cabb63e3dd`) runs two changes together. For the control, set both `GRID_METAL_DIRECT_DRAWS=0` and `GRID_METAL_SKIP_EMPTY_COMPUTE=0` before launch. The first is a developer switch. Unset both for the candidate. Verify `metalfx spatial_direct_draws` and the actual extents.

1. Choose direct draws for a newly created race viewer with MetalFX Spatial on Metal. Keep the choice for that camera's lifetime. Bevy still builds instance data on the GPU. Its indirect frustum and range checks no longer run for the view. Bevy's CPU visibility tests remain. In wgpu 29 the Metal backend loops over the indirect draw count. Sampled opaque, masked and shadow phases had median indirect capacity of 1,356 and 1,751 commands on Donington and Istanbul Park (491 and 419 API calls). The direct path had 1,353 and 1,751 API calls. These counts describe the submission path, not how many primitives reached the screen.
2. As in the render pass, advance wgpu's usage trackers after the compute pass on the still-open encoder. Metal buffer and texture transitions emit no commands. If a discarded surface needs clearing, keep the separate buffer and its original placement before compute.

**Optics regression caught during testing.** Direct draws split Bevy's sorted batch sets at mesh changes. Applying the small-cover decision to individual pieces changed blending inside the BMW's rear lights. Reordering opaque bins and disabling the optical pass fusion or scissor alone did not resolve it. The replay now evaluates adjacent compatible cover draws as a set, using the pipeline, draw function, material group, mesh slabs and lightmap slab. Each draw keeps its original instance range and order. Recheck these keys against Bevy's sorted GPU batcher when upgrading.

| Circuit | Pair 1 FPS | Pair 2 FPS | Pair 3 FPS | Mean FPS | Frame time saved per pair, ms |
| --- | ---: | ---: | ---: | ---: | ---: |
| Donington | 43.03 → 45.57 | 43.97 → 45.26 | 44.50 → 46.08 | 43.83 → 45.64 | 1.29, 0.65, 0.77 |
| Istanbul Park | 43.94 → 45.24 | 43.27 → 44.23 | 43.01 → 44.97 | 43.41 → 44.81 | 0.66, 0.499, 1.01 |

The first and third pairs ran the candidate first on Donington and last on Istanbul Park. All 12 starts retained focus and had 18 selected stats windows with matching final poses per track and no invalid or lost GPU samples. Mean paired savings were 0.91 and 0.72 ms. One candidate main-loop hitch on Donington reached 54.37 ms. The slower first Donington control had a median 9.19 ms on the main thread. Removing that pair still gives 0.71 ms mean savings there.

**Longer races.** Two reversed pairs per circuit ran 5,400 ticks with `GRID_PRESENT_TRACE=1`, evaluating [500, 5400). Donington ran at 43.94 → 45.32 and 44.49 → 45.91 FPS. Istanbul Park ran at 44.44 → 45.81 and 44.55 → 46.22. The fraction of `present_done` intervals over 33.333 ms on Istanbul rose from 3.2% to 4.7%. These timestamps are taken on the CPU. Check the drawable's presentation time separately.

**Metal presentation.** A separate diagnostic build (`0f4f0255e3a6`) read `MTLDrawable.presentedTime` from presentation callbacks for two further 5,400-tick pairs per track, reversing the run order. All retained adjacent display intervals had both endpoints. Excluded an additional Istanbul pair whose control had 347% median background CPU during indexing and one missing interval. In the retained long pairs, median background CPU per run was 85–95% of one core. No sampled swap-outs. Thermal status was unavailable.

| Circuit | Display FPS, pair 1 | Display FPS, pair 2 | p95, ms | p99, ms | Display intervals above 29 ms, pairs 1 and 2 |
| --- | ---: | ---: | ---: | ---: | ---: |
| Donington | 44.00 → 45.24 | 43.97 → 45.33 | 33.33 → 29.17 | 33.33 → 33.33 | 31.38% → 23.29%, 31.82% → 21.98% |
| Istanbul Park | 44.19 → 45.48 | 44.10 → 45.52 | 33.33 → 33.33 | 33.33 → 33.33 | 30.25% → 19.74%, 30.48% → 19.62% |

The diagnostic measures time between distinct presentations. The 29 ms threshold includes the recurring 29.17 ms step without cutting through the 33.33 ms step. Median native command buffers in the largest submission fell from 120 to 104–105. Median GPU start-to-end spans fell from 21.06–21.09 to 20.65–20.69 ms on Donington and from 21.69–21.70 to 21.17–21.21 ms on Istanbul. The internal shadow and prepass markers change scope with indirect processing and cannot explain the total GPU time on their own.

One additional 1,620-tick interaction check with the same diagnostic build, engine FPS, control / direct only / compute only / both, gave 44.58 / 45.39 / 44.77 / 46.40 on Donington and 43.70 / 44.21 / 43.52 / 45.40 on Istanbul. The decision rests on the paired results for the combination.

**Image check.** Repeated the control and compared all six pairs on the final release code at ticks 425, 660 and 895. Pinned interpolation, race HUD on and performance overlay off. Full-frame luminance SSIM ranged from 0.99362 to 0.99998 against the candidate and 0.99183 to 0.99998 against the repeat. The fixed rear lights matched visually. No visible regression in the sampled vehicle edges, track, smoke or shadows. Flags moved between runs. This covers the two sampled chase views and cannot establish parity for every material, camera or circuit.

**Other experiments.** In local builds, skipping the reflection overlay reduced median transparent draws from 156.5 to 35 on Donington but did not improve FPS there. Reusing Metal resource declarations and raster state together with shader shortcuts missed the threshold. Neither changing static cell width (16–256 m) nor combining adjacent render passes and deferring transit buffers gave a repeatable gain on both circuits. A shadow-only direct path with the compute change saved 0.28 and 0.04 ms in one pair. Reusing a shadow lookup within a fragment did not help. A CPU-only mesh setup failed Bevy resource validation before racing. None of these probes ship.

#### Temporal after the macOS default changed

[G470](../log/G0470.md) repeats the submission experiment after [G469](../log/G0469.md). On the M4, use a locked Rust 1.99.0 release with the developer switches, AC power and a muted fullscreen BMW chase race with 11 opponents, Enhanced, FIFO with latency 2, 1512×945 to 3024×1890. Omit the MetalFX key and check that Temporal logs `order=before_type2`. Leave empty compute buffer suppression enabled on both sides. Set `GRID_METAL_DIRECT_DRAWS=0` for the indirect control and check `metalfx temporal_direct_draws` at startup.

Short test, 1,620 ticks per race, frame-weighted FPS for stats windows ending at ticks 500–1570, no captures. Three pairs per circuit in the same executable (`42606c674f2c`). The order was indirect first on Donington in pairs 1 and 3, direct first in pair 2. Istanbul used the reverse. All 14 starts including the two separate references had 17 retained windows, matching final poses per track and zero unfocused frames, invalid or lost GPU intervals there.

| Track | Indirect FPS | Direct FPS | Mean frame time saved |
| --- | --- | --- | --- |
| Donington | 35.96, 34.98, 35.75 | 35.65, 35.81, 36.51 | 0.33 ms |
| Istanbul Park | 34.41, 34.63, 35.53 | 35.65, 35.92, 36.12 | 0.84 ms |

Donington lost 0.24 ms in one pair. Its signal is weaker than Istanbul's. A separate single reference at the tree merged in #120 (`8d4a81a32791` executable) gave 32.61 and 31.10 FPS. The difference from those references includes the other changes in #118. Avoid attributing it to direct drawing alone. These are engine timings. The GPU counters change scope when indirect processing changes.

**Transparent commands.** A temporary counter walked batch leaders in phase order before optical regrouping. It skipped followers and empty batches. In the last 450 plans of separate deterministic single-step Temporal captures, median leader counts were 256 and 296, including 97 and 125 optics leaders. Respectively 144 and 155 adjacent pairs shared the pipeline, draw function, material binding group, lightmap slab, mesh slabs and cover class. Only 23 and 26 also shared the exact material asset. These are upper bounds before transform, vertex layout, instance and replay order checks. A separate offscreen render had no optical covers in its median sample. It cannot stand in for the live Temporal path. Keep the sort and replay boundaries intact. Profile the busiest material variants and their fragment cost before pursuing a shared index buffer.

**Longer races.** In the locked build without the inspection counter (`cc047dbf76d1`), run 5,400 ticks with `GRID_PRESENT_TRACE=1`. Measure 500–5350. Times below are consecutive CPU-side `present_done` intervals, including only adjacent frame numbers. They do not measure display scanout, GPU duration or input latency. Reject an Istanbul control with 801 unfocused frames. Every retained run has a matching final pose on its track.

| Track | Order | Engine FPS, indirect → direct | p95 ms | p99 ms | Above 33.33 ms |
| --- | --- | --- | --- | --- | --- |
| Donington | direct first | 34.95 → 36.24 | 34.72 → 33.93 | 39.44 → 39.04 | 11.69% → 7.54% |
| Istanbul Park | indirect first | 36.88 → 37.62 | 31.30 → 33.26 | 37.02 → 38.06 | 3.11% → 4.76% |
| Istanbul Park | direct repeat | excluded → 37.81 | — → 33.17 | — → 37.87 | — → 4.46% |

The reverse Istanbul control lost focus for 2,082 frames. The second direct run again had more long intervals than the clean first control. There is only one complete long pair on this track. Leave Temporal on indirect draws and enable the direct path for development with `GRID_METAL_DIRECT_DRAWS=1`. Spatial still defaults to direct draws. This is a camera creation decision. The camera retains the selection over resolution and scaler changes.

**Image check.** Separate 925-tick runs, one tick per frame, no interpolation, chase camera. At ticks 425, 660 and 895 on each track, both draws and repeated controls reached the requested tick and matched the track's final pose. Mean absolute RGB differences against the first indirect run were 0.16/0.57/0.69 on Donington and 0.53/0.61/0.62 on Istanbul (8-bit units). Repeating indirect gave 0.14/0.55/0.09 and 0.54/0.73/0.63. These include the live HUD. Donington 895 differed more than the repeat. Its largest differing 126-pixel tile was over the minimap. Median peak-to-trough luma proxy (mean RGB, columns 1020–1699, rows 1080–1199 across the wing) stayed at 216.3 codes in all four captures. No claim of identical pixels or temporal stability from isolated frames. The diagnostic and final timing builds forced direct by default. The final selector keeps the measured indirect path by default.

**Projection cost.** For a finite bounding box inside the clip depth slab, project eight unique corners instead of clipping and projecting both endpoints of twelve edges. Keep the existing path at either depth plane and for unsafe W. With Rust 1.99.0 and glam 0.32.1 on M4, compare the two projection routines on 100,000 synthetic boxes with each of ordinary and infinite reverse perspective. All 200,000 integer rectangles matched. Median times over 11 alternating repetitions after three warm-ups were 53.1 → 20.4 and 53.6 → 20.1 microseconds per thousand boxes. This is an isolated CPU saving, too small to explain the FPS changes.

#### Packed Temporal output and direct Metal draws

This supersedes the default draw policy in G470 for the early Temporal path. In the Type2 motion path, CheapFinalMerge already rounds the final colour to the original display's 8-bit codes. Write those codes through a linear UNORM view. The existing display material samples the sRGB view of the same texture, so sharpening still works on linear light. This halves bytes per texel for that write and subsequent display reads. It costs an additional 21.8 MiB at 3024×1890 because late MetalFX still needs a writable RGBA16F destination. Retain the float pipeline during warm-up and for late reconstruction. Keep linear reconstruction, the two RGB10 stages, exposure, cut detection, sharpening and UI resolution unchanged.

**Reproduction.** Same M4, AC, macOS 15.7.7 and locked developer release settings as G470. Fullscreen, muted BMW chase, autopilot, 11 opponents, Enhanced, Temporal before Type2, FIFO latency 2, 1512×945 → 3024×1890. Start with the default and compare with `GRID_PACKED_GRADE=0 GRID_METAL_DIRECT_DRAWS=0`. Use `GRID_METAL_DIRECT_DRAWS=0` alone to isolate packing. The player build ignores both overrides. The diagnostic executable (`3a31519fbb7e`) used explicit switches for the same variants, recorded drawable presentation times and included two rejected experiments. No screenshots during timing. Frame-weighted engine FPS from one-second windows ending between tick 500 and 50 ticks before completion. Matching final poses per track and run length. Zero unfocused frames, lost or invalid GPU intervals in retained windows.

| 1,620 ticks | Float, indirect | Packed, indirect | Packed, direct |
| --- | --- | --- | --- |
| Donington | 35.65 / 33.79 / 35.80 | 36.58 / 32.12 / 36.73 | — / 36.65 / 37.34 |
| Istanbul Park | 34.84 / 35.14 / 35.51 | 35.89 / 35.69 / 36.56 | — / 36.98 / 37.73 |

The first round screened individual changes. The next two reversed the order of the combined and control runs. Keep Donington's low second round in the table. The packed run had an unusual 79.17 ms displayed p99 and a later sample during the same round showed heavy indexing and contacts activity. Attribution is uncertain. Packing alone won five of six pairs. The broad GPU post marker did not consistently decrease, so these results measure the whole frame.

**Long control.** One pair per circuit, 5,400 ticks and 77 retained windows per run. Control first at Donington, last at Istanbul. Compute displayed intervals from consecutive Metal drawable presentation times with no missing pairs in these windows. The 34 ms cutoff separates 33.33 ms and longer display intervals without rounding ambiguity.

| Track | Engine FPS | Displayed FPS | Displayed p95 / p99, ms | Displayed >34 ms | CPU present >33⅓ ms |
| --- | --- | --- | --- | --- | --- |
| Donington | 34.29 → 36.62 | 34.28 → 36.62 | 37.50 / 41.67 → 33.33 / 37.50 | 8.23% → 3.06% | 15.67% → 10.07% |
| Istanbul Park | 36.30 → 38.01 | 36.32 → 38.03 | 33.33 / 37.50 → 33.33 / 37.50 | 2.41% → 1.80% | 4.12% → 4.85% |

The Istanbul CPU tail still worsened slightly, but the display did not show a corresponding regression in this sample. The time from first GPU command start through last command end in the main submission fell from 24.91 to 23.89 ms and 22.99 to 21.96 ms respectively. This span includes inter-command gaps. Do not equate it with shader time or add drawable waits to it.

**Rejected variants.** Splitting commands before post alone gave 35.38 / 34.99 FPS. Suppressing centre colour writes for paired lenses gave 35.74 / 35.21. Both with packing gave 36.71 / 35.99, but raised Donington's displayed >34 ms share from 6.40% to 12.92%. Pairing the lens change with packing alone gave 34.64 / 36.04. No clear incremental win across both circuits. Keep the existing transparency path.

**Image check.** Capture one simulation tick per frame with interpolation off at ticks 425, 660 and 895. Compare RGB in x=370..2599, y=360..1599 to avoid the FPS readout. Mean absolute differences in 8-bit levels for the combined path were 0.34 and 0.78. Repeating the control gave 0.31 and 0.55. Mean absolute neighbour contrast in the spoiler region (x=970..1909, y=1080..1289) changed by +0.20% and +1.63%, versus +0.06% and +1.72% for the repeat. No systematic softening in these samples. They cannot establish pixel identity or rule out every temporal artifact.

**Final release check.** Rebuilt without Metal callbacks or rejected experiments (`187dabc895e7`). Checked the actual default against both overrides set to zero. Verified the log markers for early Temporal, direct draws and packed output on both circuits. The first Donington default lost focus for 625 sampled frames. Discard that pair (35.69 / 38.48). Reversing the order gave 35.24 → 36.98 FPS. Istanbul gave 35.21 → 35.89 and 35.87 → 36.95 FPS. Each usable run retained 17 windows with no missing GPU intervals or unfocused frames. Istanbul's CPU present intervals above 33⅓ ms increased from 5.63% to 9.84% and 5.35% to 8.20%. These short runs have no drawable callbacks. Do not infer a display improvement for every start.

**Next.** Recheck start versus steady-state display cadence over more long pairs on Istanbul, including camera changes. Split motion sampling from final merge timing to locate the remaining full-resolution cost. Profile transparent draw encoding separately from material traffic before changing replay order. The long means still need about 10.64 and 9.64 ms per frame respectively to reach 60 FPS.

#### Temporal motion, colour and lens replay follow-up

G471 remains the default. These trials use the same AC-powered M4, Rust 1.99.0 locked release, Enhanced, muted fullscreen BMW chase with 11 opponents, FIFO latency 2 and 1512×945 → 3024×1890. The test tree was `645b8ac5` (main through `fb035ecd`). Use the race.ini and race-istanbul.ini autopilot scenarios with the FPS overlay, GRID_PRESENT_TRACE=1 and GRID_GPU_DETAIL=0. All controls used Temporal before Type2, packed display codes and direct draws. Compare frame-weighted FPS in stats windows ending at ticks 500 to N−50. The main short comparisons used 1,620 ticks and 17 windows. The long pair used 5,400 ticks and 77 windows. All main comparisons matched final poses per track and run length, with zero unfocused frames and no reported lost or invalid GPU intervals. The separate timing experiments include one 16-window run and two runs with GPU queries disabled. A preliminary screen overlapped another benchmark and included focus losses. Exclude that entire screen and the interrupted restart.

**Five changes in one executable** (`216762f88058`). The motion variant shared coincident taps at zero velocity and tested reciprocal square root for clamping. The packed grade variant obtained texel size from the source dimensions, skipping zero-weight softening or bloom samples. The transparent variant preserved the lens centre raster and depth writes in the same pass as paired colour resolve and adjacent stock draws. The last two changes skipped the low-resolution scene copy after consecutive successful early reconstructions and reused Type2 bind groups.

| Track | Control → all five, short pair 1 | Short pair 2 | Long pair | Long CPU present p99, ms |
| --- | --- | --- | --- | --- |
| Donington | 36.33 → 36.27 | 36.76 → 36.43 | 36.23 → 35.82 | 38.73 → 35.76 |
| Istanbul Park | 37.22 → 37.02 | 35.26 → 36.62 | 37.96 → 37.75 | 37.96 → 39.07 |

In pair 1 the candidate ran first on Donington and last of the two on Istanbul. Pair 2 reversed the order. The long pair repeated the first order. One Istanbul gain failed to repeat. CPU present intervals are not drawable display times.

None of the 77 windows in either long pair reached 40 FPS. On Donington, mean CPU command encoding per window moved from 2.59 to 2.55 ms and submit from 3.89 to 3.78 ms, while drawable acquisition grew from 15.82 to 16.23 ms. Istanbul showed the same pattern (2.58 → 2.50, 3.79 → 3.61 and 14.86 → 15.36 ms). These are unweighted window means. A blocked acquire can reflect work still in flight or display pacing. Its duration is not a budget that can simply be recovered by skipping the wait.

| Short screen, FPS | Donington | Istanbul Park |
| --- | ---: | ---: |
| Pair 1 control | 36.33 | 37.22 |
| Motion and grade | 36.08 | 36.55 |
| Lens pass fusion | 36.37 | 36.77 |
| Copy suppression and bind group reuse | 36.05 | 36.27 |
| Pair 2 control | 36.76 | 35.26 |
| Motion | 36.45 | 36.76 |
| Grade | 36.52 | 36.49 |
| Bind group reuse | 36.47 | 36.79 |
| Lens pass fusion and copy suppression | 36.55 | 36.54 |

**Combining the full-resolution passes.** A compute trial (`18f2d2d4cf1f`) kept a 17×17 tile of motion-filtered RGB10 codes in workgroup memory for 16×16 output pixels. The extra row and column supply the +0.4 texel merge footprint. This skips the exposed target round trip but recomputes 33 halo pixels per full group. A separate trial (`577958c32235`) kept the two raster passes and moved adaptation and motion before the independent bloom passes. Each row is two opposite-order comparisons without the extra pass timestamps.

| Track | Compute tile, control → trial | Earlier motion, control → trial |
| --- | --- | --- |
| Donington | 37.17 → 36.28 and 36.28 → 35.72 | 37.15 → 36.76 and 36.96 → 36.75 |
| Istanbul Park | 36.17 → 35.27 and 36.52 → 35.34 | 36.89 → 36.60 and 36.47 → 36.47 |

**GPU timing.** Separate profiling runs used start-of-vertex and end-of-fragment pass timestamps. Standalone blit markers gave misleadingly small gaps (about 0.02 ms around motion). Pass intervals overlap heavily on this GPU. Do not sum them or read the first pass duration as an isolated cost. End timestamps were ordered throughout the selected samples. The table shows median differences between successive fragment completions, not the savings available by removing either pass.

| Track | Samples | Type2 passes | Previous completion → motion end | Motion end → grade end |
| --- | ---: | ---: | ---: | ---: |
| Donington | 671 | 14 | 0.437 ms | 0.250 ms |
| Istanbul Park | 632 | 17 | 0.444 ms | 0.335 ms |

Istanbul ran three additional softening passes. The first RGB10 conversion spanned about 3.28 ms from vertex start to fragment end on both tracks and can include waiting for reconstructed colour. Isolate that dependency before optimizing its conversion math. No candidate produced a repeatable gain on both tracks. We stopped before image comparisons, removed the temporary instrumentation and kept the renderer unchanged.

**Observer effect.** On the same binary we compared ordinary frame markers with additional start and end queries on every Type2 pass plus a per-frame print. Donington improved in both short repeats (36.63 → 38.69, 36.77 → 38.31). Istanbul's short pair gave 36.92 → 36.73. The long pair gave 36.58 → 38.30 and 37.72 → 36.88 respectively. Disabling frame GPU queries altogether increased the fraction of CPU present intervals above 33⅓ ms to 30.25% and 40.00% in single short runs. Use equal instrumentation on both sides of any comparison.

A second probe (`99bff1018055`) added just three pairs of timestamps on the last three passes, without per-frame prints. The table shows engine FPS and the percentage of CPU present intervals longer than 33⅓ ms. Each cell compares ordinary markers → three additional pairs.

| Track | Short run 1 | Short run 2 | Short run 3 |
| --- | --- | --- | --- |
| Donington, FPS | 37.26 → 38.30 | 37.02 → 38.47 | 37.26 → 38.86 |
| Donington, slow intervals | 11.30% → 3.83% | 15.17% → 4.41% | 13.66% → 2.87% |
| Istanbul Park, FPS | 36.60 → 34.38 | 37.54 → 36.97 | 36.96 → 36.93 |
| Istanbul Park, slow intervals | 8.29% → 12.69% | 5.58% → 6.46% | 5.99% → 8.36% |

The first Istanbul probe had 16 windows and higher main-thread cost. The next two full pairs still showed no benefit there. The change in timing on Donington alone does not justify adding queries to the default path.

**Next measurements.** The long controls need to save about 5.38 ms on Donington and 4.12 ms on Istanbul to reach 45 FPS. Keep the query layout fixed. Use an external Metal trace to separate the wait for the Temporal output from the first RGB10 conversion. Compare the opaque and shadow passes, the final colour work, command buffer completion and actual drawable presentation times. Check slow intervals as well as mean FPS, then compare matched frames in motion before accepting a faster path.

**Previous plan.** Of 156 one-second windows per circuit in the two longer engine traces, windows below 45 FPS fell from 104 to 46 and from 85 to 41. On the direct path the slower windows still had more transparent draws (median 349 vs 265 and 344 vs 241) and more CPU time encoding commands. Break these down by pipeline and compatible adjacent draws. Test a shared index and vertex allocation for adjacent car parts that use the same material and transform, keeping the optical replay boundaries above. Recheck chase, cockpit and rear views. Compare presentation timestamps and the number of slow windows before judging steady performance.

#### Reusing the filtered daylight sky on Metal

**Finding.** Xcode 26.3 Metal System Trace on `c0ce14a6` showed that Bevy filtered the atmospheric sky cube for diffuse and specular lighting on every frame. This ran even with static vehicle reflections. At Donington the median active compute intervals labelled `lightprobe_radiance_map` and `lightprobe_irradiance_map` were 5.85 and 5.39 ms. At Istanbul Park they were 9.17 and 5.79 ms. The first Type2 fragment interval after reconstruction took about 0.75 and 0.79 ms. These are individual intervals, which can overlap or split. The earlier 3.28 ms vertex-to-fragment span included other work. The frame comparisons below measure the actual savings.

**Change.** [The MetalFX race camera](../crates/grid-app/src/sky_filter.rs) keeps the last filtered lighting maps when the raw sky has changed very little. Bevy still renders the raw atmosphere and the visible sky. The new system runs after bind group preparation and before downsampling. It removes only the eligible probe's generator bindings for that frame, so Bevy skips its copy, mip generation and convolutions. Bevy 0.19.1 reinserts the bindings on every prepare, including cache hits. Verify that contract on upgrades. Retain the original kernels, map sizes, sun shadows and vehicle reflection path.

This is a bounded approximation. Refilter at least once every 24 rendered frames, sooner after more than 1 m of vertical or 32 m of total displacement from the filtered source. Generation reads the previous raw cube before Core3d draws the next one. After a key change, run the filter twice before allowing reuse. The key covers the camera entity, three map textures, sun direction, colour and illuminance, scattering medium ID, atmosphere transform, albedo and radii. Clear history during Temporal cuts, missing or ambiguous inputs and pipeline warm-up. Leave timeline lighting, other probes, native resolution without MetalFX and other backends alone.

**Control.** M4 on AC, macOS 15.7.7, Rust 1.99.0, Bevy 0.19.1, wgpu 29.0.4. Locked release `fe6c63b6f7e0`. Set `GRID_METAL_SKY_CACHE=0` for the developer control. Leave it unset for normal play (the test harness set it to 1). Check `metal_sky_cache active=true` only with reuse. BMW 320si on autopilot from 12th, chase view, Enhanced, muted fullscreen, FPS overlay, FIFO latency 2, Temporal before Type2, packed display, direct draws, 1512×945 → 3024×1890 throughout. Same tick ranges and frame weighting as the preceding study. Two short pairs in opposite orders and one long pair per circuit. No profiling or screenshots in these runs. Each pair matched final pose, with no unfocused frames or reported invalid or lost GPU intervals.

| Track | Short pair 1, FPS | Short pair 2, FPS | Long pair, FPS | Long CPU present p99, ms | CPU intervals over 33⅓ ms |
| --- | --- | --- | --- | --- | --- |
| Donington | 35.48 → 57.15 | 37.29 → 58.26 | 36.20 → 57.06 | 39.78 → 28.58 | 12.71% → 0.16% |
| Istanbul Park | 37.39 → 49.90 | 37.22 → 54.04 | 36.16 → 55.72 | 38.85 → 29.21 | 7.52% → 0.32% |

At Donington the control ran first in short pair 1 and the long pair. Istanbul used the reverse order. The long pairs saved 10.10 and 9.71 ms per frame. Mean acquisition per stats window dropped from 15.38 to 2.69 ms and 15.02 to 3.50 ms. Every control window in the long runs was below 45 FPS. All 77 candidate windows on each circuit exceeded 45 FPS, with minima of 49.29 and 46.66. One of the 68 short candidate windows fell below 45 (43.25 at Istanbul). These are window means, not minimum instantaneous frame rates.

**Presentation check.** Separate short races with a four-second Metal System Trace request attached to grid-app after tick 520. Reference `413094de229e` before the patch and candidate as above. Thermal status was nominal. Filter displayed surfaces to the IDs in DRIG's Core Animation present requests. Compare adjacent display starts where the preceding end matches the next start within 2 µs. The table excludes truncated edges. Instruments reported backdated signposts, so use exported completed traces. Neither sample is a sustained display measurement.

| Track | Display intervals | Display FPS | Display p50 / p95 / p99, ms, control | With reuse |
| --- | --- | --- | --- | --- |
| Donington | 166 → 259 | 35.89 → 57.72 | 29.17 / 37.50 / 37.50 | 16.67 / 25.00 / 29.17 |
| Istanbul Park | 157 → 222 | 34.76 → 49.24 | 29.17 / 37.50 / 37.50 | 20.83 / 29.17 / 33.33 |

DRIG GPU activity overlapped 98.0% and 98.9% of the control's buffer waits. With reuse, only 11 and 10 active radiance intervals appeared for 262 and 225 presentation requests respectively. Waiting for the drawable fell without changing the present mode or queuing extra frames.

**Image check.** Separate single-step runs with FPS overlay off, `GRID_MAX_TICKS_PER_FRAME=1`, `GRID_TICK_INTERPOLATION=0` and `GRID_WINDOW_SHOT_TICKS=425,657,658,659,660,661,662,663,895`. Compared each capture with both the candidate and a second control at the exact tick and alpha 1.0. The median 8×8 luminance SSIM at Donington was 0.99354 against 0.99128 for the repeat. Istanbul gave 0.98892 against 0.98882. At Istanbul tick 895 the candidate differed more than the repeat (0.99465 versus 0.99920). Moving flags differed between captures. No visible loss in the sampled lighting, bodywork or shadows. This does not establish pixel identity or cover all camera moves, elevations or weather.

Across the seven consecutive samples per circuit, the largest step in mean frame luminance on a 0–255 scale was 0.245 and 0.154 with reuse. Control repeats reached 0.247 and 0.169. The sample does not isolate a known refresh instant. A separate short Spatial fallback pair per track gave 45.71 → 59.66 and 44.13 → 59.20 engine FPS. Keep Temporal as the default. No driver data, captures or game files are included here.

**Remaining work.** For a sustained 60 FPS the long means still need about 0.86 and 1.28 ms per frame, plus headroom for the slowest windows. Check the periodic refresh cost on hills and after camera switches. Compare MetalFX preprocessing and postprocessing against simultaneous shadow and SSAO work with the same query layout before adjusting the queue. Inspect the 60 Hz pacing path near the cap. A 45 FPS window floor on these two long samples does not guarantee that floor on other tracks.

#### Temporal on hills and first cockpit entry on macOS

**Cold entry.** A BMW 320si on Spa first entered head-cam at tick 2335 on the merged reference `473ba4ec`. The CPU intervals between completed presents were 95.17, 203.96, 86.93 and 51.55 ms. In the 203.96 ms interval the render thread spent 195 ms encoding. A second run with a warm driver cache did not reproduce that stall. With `GRID_PIPELINE_TRACE=1` the first cockpit switch queued nine pipelines in four frames. These covered door shadows, shell depth and cabin ownership. A tenth shell layout appeared later. Bevy 0.19.1 runs `create_pipeline_task` synchronously on macOS even with the window's normal settings.

**Warm-up.** Rendering every mesh behind the cover misses passes gated on the actual cockpit view. After the dither pass, draw a real interior shot under the cover with normal culling. Queue both shell and receiver variants for exterior layouts even outside the fitted sun view. Return to the selected view before lifting the cover. The shot overrides only the displayed rig. It leaves the driver's selected view and profile alone. The extra phase ran for 12 frames (356 ms at Spa, 369 ms in San Francisco in this pair). Driver cache state affects loading time. The savings during play are a trade for work at startup.

**Lighting.** The atmospheric cube in Bevy's `environment.wgsl` uses directions from its cube faces. The local basis in `prepare_atmosphere_transforms` depends on the observer position and a fixed world reference. Turning the camera alone does not change it. Keep the two initial passes for new lighting or resources. Reuse a filtered result for at most 119 intervening frames while the previous raw source stays within 4 m vertically and 128 m overall. This is a wider spatial approximation than G473. Displacement accumulates relative to the filtered source, including across a view switch. The visible sky, the raw cube, vehicle reflections and Temporal history rejection still run as before.

**Frame pacing.** On macOS at an automatic pace near 60 Hz, wait for three successive drawable waits over 1 ms before shifting the deadline. This filters isolated waits without changing the present mode or queue depth. `GRID_METAL_PACE_WAITS=0` retains G473's immediate response in a developer build. At plain FIFO with refresh pacing off the reference gave 57.50 and 53.71 FPS. With the new sky policy and the old deadline logic, one short pair yielded 58.23 and 55.29 FPS. The combined configuration needs the paired checks below. A lone short pair cannot isolate the contribution of the timer.

**Throughput.** Same locked M4 setup as G473, BMW from slot 12 in a 12-car field. Muted fullscreen, Enhanced, autopilot, 1512×945 → 3024×1890 MetalFX Temporal, packed grade, FIFO latency 2, FPS overlay, `GRID_PRESENT_TRACE=1`, `GRID_GPU_DETAIL=0`. Use fixed chase view and separate runs for pipeline trace, display trace and screenshots. Frame-weighted engine FPS from one-second windows ending between ticks 500 and N−50. CPU percentiles use consecutive `present_done` intervals, which are distinct from display times. Reference first on both tracks in pair 1, second on both in pair 2. In the long pair the reference ran first on Donington and last on Istanbul Park. First candidate `dd3c5d83fcc0`, then `b484e7992a6c` with the extra shell layout warm-up.

| Track | Short 1 FPS | Short 2 FPS | Long FPS | Slowest long window FPS | Long CPU p95 / p99 / max in ms | Over 33⅓ ms |
| --- | --- | --- | --- | --- | --- | --- |
| Donington | 57.95 → 58.85 | 57.13 → 58.50 | 57.32 → 58.30 | 50.30 → 51.63 | 25.14 / 27.57 / 105.51 → 24.32 / 27.06 / 36.63 | 8/4450 → 3/4518 |
| Istanbul Park | 54.47 → 56.38 | 55.55 → 56.59 | 56.86 → 57.98 | 51.92 → 52.16 | 25.23 / 27.62 / 48.38 → 23.52 / 26.67 / 35.32 | 5/4414 → 1/4501 |

Each short run covered 1,620 ticks and 17 measured windows. Each long run covered 5,400 ticks and 77 windows. Matched final poses, no focus losses or invalid or lost GPU intervals. The long mean savings (0.293 and 0.339 ms) fall below the 0.5 ms throughput target for a new rendering path. The existing path's CPU p99 improved in all six pairs by 0.51–2.18 ms. The two long runs still missed 60 FPS in 66 and 73 windows.

**Camera stress.** Run the same 5,400 ticks with `GRID_CAMERA_PRESSES=3,1` and `GRID_PIPELINE_TRACE=1`. Measure from the change request, including the half-second blend, or the large orientation reversal for look-back and release. Require a second of driving before and after the event. Include completed presents in [−100, +1000) ms relative to the event frame. The 42 windows per track include 14 changes, 14 rear views and 14 returns. These runs differ from the original five-second press cadence and from the fixed-camera pairs. Use them to detect stalls, not to attribute a speedup.

| Track | Driven elevation range | View changes, mean FPS before → during | Max change / look / return, ms | First head-cam interval window max, ms | Head-cam window FPS range |
| --- | --- | --- | --- | --- | --- |
| Spa | −37.9 to 47.8 m | 54.34 → 54.73 | 34.49 / 35.65 / 35.76 | 27.83 | 49.8–50.8 |
| San Francisco | 1.4 to 83.5 m | 55.31 → 54.20 | 36.04 / 43.45 / 38.97 | 26.35 | 51.3–53.3 |

None of the 84 event windows in `50efcea71cba` reached 50 ms. The two 5,400-tick runs gave 54.52 and 54.72 engine FPS. No new cockpit pipeline after the cover lifted on either route. This establishes that those builds moved compilation to loading. The driver cache was not forcibly cleared, so this is not a controlled cold-cache speed ratio. A cockpit can still be slower throughout its use. For example, on Spa the first entry went from 60.0 to 50.4 FPS and the next second averaged 50.3. The 512×128 mirror was enabled every frame when visible.

**Other stalls.** The reference also had a 428 ms interval near Spa tick 977 outside a camera switch. A separate trace at that point exposed a new dithered stock material on an opponent lamp. During a level transition the prepared replacement may temporarily give way to the stock material. Draw a deduplicated stock specimen with the fade range under the cover. Against `b484e7992a6c`, this warmed seven extra pipelines per track. Late PBR alpha-blend pipeline counts fell from two to one at Spa and three to two in San Francisco. MPJRI251 still produced a late variant, and a separate alpha-blend layout appeared near the start. Treat the link to the original 428 ms stall as a hypothesis. No per-pipeline timestamp from that run identifies its cause.

**Profiling limits.** Xcode 26.3 Metal System Trace, six-second requests attached after tick 520 in separate runs. Use the same Core Animation surface selection and contiguous intervals as G473. Active radiance intervals per presentation request fell from 15/377 to 3/331 on Donington and 14/328 to 3/325 on Istanbul. The raw cube still ran approximately once per frame. The trace runs themselves showed 56.93 → 49.54 and 49.61 → 49.31 displayed FPS. The first Donington export overlapped the candidate process, which logged multiple CPU stalls over 60 ms. Do not treat those traces as evidence of improved display cadence. No thermal warning was recorded. No control over other desktop processes.

**Isolated repeat.** Repeat with three-second requests and postpone export until all four races finish. Use the same reference and the tested binary `0a1cc7b80b97` after removing the raw cube experiment. Candidate first at Donington, reference first at Istanbul. No compilation or capture export during either pair.

| Circuit | Contiguous intervals | Display FPS | Display p50 / p95 / p99 / max in ms |
| --- | --- | --- | --- |
| Donington | 205 → 212 | 58.64 → 58.75 | 16.67 / 25.00 / 29.17 / 37.50 → 16.67 / 20.83 / 29.17 / 33.33 |
| Istanbul Park | 174 → 175 | 49.60 → 49.94 | 20.83 / 29.17 / 33.33 / 37.50 → 20.83 / 25.00 / 33.33 / 33.33 |

The p95 shortened by one 4.17 ms step in both samples. Display p99 was unchanged. These are brief instrumented samples of a busy section, not sustained display rates. The small mean differences alone are inconclusive.

**Rejected raw cube experiment.** On the same build (`c3b47f2b7f76`), omit the raw cube when the following pass will reuse the filter. Short paired FPS went 59.17 → 59.38 and 56.43 → 58.18 at Donington, 55.41 → 56.36 and 55.91 → 55.90 at Istanbul. Long means of 58.59 and 58.23 saved only 0.083 and 0.072 ms relative to the preceding long candidate. Keep the unfiltered source live every frame. This also keeps it current on unexpected changes to lighting or pipeline readiness.

**Lighting check.** Use `GRID_METAL_SKY_CACHE=0` for full filtering and default caching for the candidate. Keep the FPS counter off, `GRID_TICK_INTERPOLATION=0`, `GRID_MAX_TICKS_PER_FRAME=1` and the raw source live. During this check the experimental build used `GRID_METAL_SKY_SOURCE=0` before the experiment was removed. Use `GRID_WINDOW_SHOT_TICKS=1100,1870,2140,2141,2142,2980,3580` for Spa and `3300,3950,4300,4301,4302,4700,5185` for San Francisco. All 14 pairs matched requested tick, alpha 1.0, car pose and camera pose in the trace. Median 8×8 luminance SSIM was 0.98809 and 0.98444. Maximum absolute difference in frame-mean luma was below 0.066 on a 0–255 scale. No obvious lighting jump or changed shadow boundary in the sampled images. Temporal history, moving flags and smoke preclude a pixel-identity claim. This check covers the selected viewpoints only. The test build ran concurrently with these captures, so exclude them from timing.

**Next steps.** The 16.67 ms target still needs roughly 0.5–0.6 ms on the two long means and 2.5–2.7 ms in the slowest windows. Check cooldown and input latency at the 60 Hz anchor, isolate the cockpit mirror from the ownership and shadow passes at identical poses, and inspect the remaining opponent fade variants. Compare SSAO and Temporal mid-processing against the same events in a shorter capture before changing the quality settings. Keep the fixed chase comparison separate from camera stress.

#### Mirror cascades and opponent reflection warm-up on macOS

**Scope.** The mirror used a rejecting frustum for each directional cascade. That kept casters out but still walked the scene, prepared empty shadow passes and allowed the mirror shader to sample them. On macOS remove only the mirror's frustum entry before light visibility. The vendored `prepare_lights` skips shadow flags and cascades for a view without an entry. Keep direct sunlight, the viewer's cascades, interior ownership and the live 512×128 mirror every frame. Other platforms retain the previous mirror frusta.

**Opponent LOD.** The 76-byte reflection vertex layout on the children of opponent 6's LOD3 parts MPJRI514, 513 and 501 compiled after loading. Both circuits queued `alpha_blend_mesh_pipeline` near frame 81. Forcing visibility alone misses hidden layer 30. During the covered dither phase, submit a detached reflection specimen on the viewer layer for each unique hidden mesh/material pair whose parent fades. Preserve the instance tag and shadow exclusions. The real parts keep their layers. This addresses a specific late compilation, with no claim of an average FPS gain from the warm-up.

**Method.** Same M4 configuration and metrics as G474, including audio off, 11 opponents, Enhanced, Temporal 1512×945 → 3024×1890, FIFO latency 2 and a 60 Hz target. Main through `b4f06d02`, reference merge `58d7f0f0`. Use the BMW on `settings/race.ini` and `settings/race-istanbul.ini`. The timing binary `c3dc19037c38` used temporary switches and a tick-based driver. From chase close, request the next view at the first displayed tick crossing 180 + 360n and hold reverse for ticks [360 + 360n, 420 + 360n). This exercises the normal camera blend and cut paths. Some boundaries land one tick later. No pipeline logging or captures during timed pairs. Each 5,400-tick run contributed 77 one-second windows ending in ticks 500–5350. Final car poses matched by track. No focus losses or invalid or lost GPU intervals in the measured windows.

**Paired results.** Engine FPS is frame-weighted. Forward cockpit FPS uses consecutive CPU `present_done` intervals assigned to the head camera, excluding scripted look-backs. Display scan-out requires a separate trace. Both long pairs use the mirror change plus warm-up. The test warm-up also covered stock blends and visible overlays. The shipping version limits the extra work to hidden reflections.

| Circuit | First build in pair | Engine FPS, control → trial | Forward cockpit FPS | CPU p99, ms | Intervals over 33⅓ ms | Slowest window FPS |
| --- | --- | --- | --- | --- | --- | --- |
| Donington | Control | 58.36 → 58.36 | 53.80 → 55.16 | 27.00 → 27.13 | 2 → 14 | 51.65 → 47.57 |
| Donington | Trial | 58.47 → 58.40 | 54.05 → 55.43 | 26.71 → 24.54 | 2 → 1 | 51.55 → 52.27 |
| Istanbul Park | Trial | 57.94 → 57.83 | 52.55 → 54.06 | 26.10 → 27.12 | 4 → 0 | 48.64 → 52.06 |
| Istanbul Park | Control | 58.09 → 58.24 | 52.57 → 54.01 | 27.35 → 27.26 | 2 → 8 | 48.64 → 47.92 |

Forward cockpit throughput improved on all 12 paired entries. Whole-run FPS was essentially flat. Each run had 15 changes and 28 reverse or return events. From 100 ms before to 1 s after each event, none of 172 trial windows or 172 control windows reached 50 ms. Worst change / reverse-or-return interval was 33.54 / 36.94 ms on Donington and 30.99 / 34.87 ms on Istanbul in the trial. A cluster of 14 intervals over 33⅓ ms on Donington came from the bonnet view at ticks 4637–4835, before cockpit entry. The slowest window included a 25.9 ms acquire. The cluster did not repeat in the reverse pair. Long intervals outside the cockpit still need work.

**Rejected SSAO variants.** Retain all 18 samples on geometry. Test early return after edge generation on all-clear 3×3 depth neighborhoods and unroll the three sample pairs per slice. The two individual 1,810-tick runs gave 57.64 and 57.50 FPS against 57.78 on Donington, 57.04 and 57.17 against 56.82 on Istanbul. With both, the mirror and warm-up, two short pairs went 57.43 → 57.76 and 57.78 → 58.08 on Donington, 54.02 → 55.02 and 56.82 → 57.15 on Istanbul. A single mirror-only run gave 58.00 and 55.55. No consistent independent SSAO win. Keep the existing SSAO and MetalFX reconstruction. These measurements do not isolate Apple's internal Temporal mid-processing.

**Image check.** Use the timing build with the same tick driver at a shorter period (120 + 240n for changes, 240 + 240n for 60 ticks looking back). Turn off the FPS overlay, disable interpolation and cap simulation to one tick per frame. Capture ticks 90, 235, 455, 800, 875, 915, 935, 990, 1050 and 1165. All 20 pairs matched the requested tick, alpha 1.0, car pose and eye pose. Median 8×8 luminance SSIM was 0.99466 on Donington and 0.99932 on Istanbul. The largest absolute frame-mean luma delta was 0.77 or less on a 0–255 scale. For a 480×144 region inside the rear-view mirror at (2480, 424), the mean absolute luma differences across the eight forward cockpit pairs were 0.49–4.09 levels. The mirror picture, cabin shading and track details remained visible in the reviewed frames. The sampled images include Temporal history and differ slightly. Exclude these captures from timings because compilation ran concurrently.

**Final smoke check.** Rebuild without the tick driver and SSAO trials. Run 2,100 ticks with `GRID_CAMERA_PRESSES=2,0.75` and `GRID_PIPELINE_TRACE=1`. Build `c774f8bbecb1` warmed the missing reflection variant on both circuits. No new pipeline on Istanbul after the cover lifted. On Donington, frame 1779 specialized a different `grid_cabin_basic` for `car_batch/2/0` without `GRID_COCKPIT_PRIORITY`. The adjacent CPU interval was 25.1 ms. The smoke check overlapped test compilation and has no weight in the throughput comparison.

**Next.** Reproduce that opponent cabin variant with a cold cache before increasing the warm-up workload. Correlate drawable waits in the bonnet section with actual display timestamps. Profile the two exterior depth passes (2048² on High) separately from mirror geometry, then compare SSAO and MetalFX compute intervals on the same poses. Sustained 60 FPS still requires about 2 ms in the forward cockpit and additional headroom in the worst windows.

#### Display timing across camera changes on Metal

**Protocol.** Start from `54d49f2c`. Use a single instrumented arm64 release (`872edfb50307`) with the G475 BMW setup and tick driver on both tracks. M4 on AC, macOS 15.7.7, Rust 1.99.0, Bevy 0.19.1, wgpu 29.0.4. Muted fullscreen, 11 opponents, Enhanced, Temporal 1512×945 → 3024×1890 before Type2, packed output, FIFO latency 2, automatic pacing on the 120 Hz display. No compilation or captures during timings. Thermal state unavailable. Background CPU load varied, including a browser renderer and intermittent window and storage services. Do not rank sub-FPS differences on one run.

**What the numbers measure.** Add a temporary Metal presented handler to each acquired drawable. Measure FPS as 1000 divided by the mean interval in ms between successive drawable IDs with positive, increasing `presentedTime`. Use the latest game tick at acquisition as an approximate label. This can be off by a frame. Keep ticks 500 through end minus 50 for throughput. Read the MetalFX command buffer's GPU start and end times in a completion handler. That span includes stalls and can overlap other work. Do not add it to the engine GPU totals. The control runs the same probes. No timing callbacks or experimental switches ship.

**Cockpit depth.** The Enhanced startup line prints a preset size of 4096. The later `shadow_layout quality=High map_size=2048` line and the actual depth attachment agree on 2048. For the authored layout, Ultra uses 4096. For 1,620 ticks, cycle at ticks 60, 180, 300 and 420, then hold the cockpit view. Clip the receiver pass to projected cabin bounds with four texels of padding and unroll the eight shell taps. In separate diagnostic runs skip one entire pass at a time. Skips can leave stale shadows and are unsuitable for play.

| Track | Control FPS | Clip + unroll | Skip receiver | Skip shell |
| --- | ---: | ---: | ---: | ---: |
| Donington | 56.56 | 54.98 | 54.58 | 56.17 |
| Istanbul Park | 53.05 | 52.97 | 51.09 | 51.64 |

One pass through the table per track in opposite order. These comparisons show no reliable gain from clipping. They cannot isolate the GPU duration of either pass.

**Camera stress.** In 1,810 ticks, test two changes to the automatic 60 Hz clock after three consecutive waits over 1 ms. Either omit the deadline correction or allow it only on a frame that slept and cap it at 1 ms plus a quarter of the wait. Separately declare a fixed 2× scale to MetalFX and share coincident Type2 taps only at exactly zero motion. Keep the offset centre sample. Each group has its own control. The combined test includes clipping, unrolling, limited correction, fixed scale and shared taps. Reverse the order of control and combined runs for the second pair.

| Test, displayed FPS | Donington | Istanbul Park |
| --- | ---: | ---: |
| Control → combined, first pair | 60.11 → 57.04 | 56.23 → 56.94 |
| Control → combined, second pair | 56.89 → 57.46 | 56.34 → 56.30 |
| Second control → no correction / limited correction | 56.89 → 56.44 / 57.34 | 56.34 → 56.77 / 57.08 |
| Third control → fixed scale / shared taps / both | 59.91 → 55.59 / 57.29 / 57.36 | 56.52 → 56.88 / 55.80 / 57.40 |

Median GPU time of the Temporal command buffer ranged from 1.72 to 1.78 ms across the short switching runs. In the second Istanbul control a 50 ms display interval at tick 612 followed a 0.038 ms acquisition for that drawable. Conversely, long acquisition can overlap work on previous frames. A shorter wait alone is insufficient evidence of smoother presentation.

**Long pairs.** Retest limited correction, fixed scale and shared taps together without either depth change. Run the control first on Donington and last on Istanbul Park. Each 5,400-tick run contributed 77 frame-stat windows. Poses matched by track. No focus loss, invalid or lost GPU intervals or gaps in measured drawable IDs. Forward cockpit excludes look-backs.

| Track | Display samples | Display FPS | Forward cockpit FPS | Display p99, ms | Intervals over 33⅓ ms | Slowest engine window, FPS |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Donington | 4,539 → 4,516 | 58.48 → 58.18 | 55.00 → 54.28 | 25.00 → 29.17 | 5 → 4 | 51.52 → 50.13 |
| Istanbul Park | 4,485 → 4,460 | 57.79 → 57.48 | 54.00 → 53.55 | 25.00 → 25.00 | 2 → 6 | 52.14 → 48.90 |

Median and p95 display intervals were 16.67 and 25.00 ms in all four runs. After acquisition, the p99 time to display rose from 43.21 to 44.05 ms and from 42.62 to 45.49 ms respectively. This excludes input and earlier work. Keep the existing renderer and pacing. The trial missed the throughput goal on both circuits, so it did not advance to visual acceptance.

**Camera events.** Check each interval tagged from seven ticks before to 62 ticks after the event. Each run had 15 camera changes and 28 look-back or return events. The worst control intervals around changes were 37.50 and 33.33 ms respectively. Look-back or return maxima were 41.67 and 37.50 ms. The trial had one interval rounding to 50 ms across 86 event windows, in the Istanbul chase transition at tick 3813 after the request at 3780. Its acquisition took 0.016 ms. Neither long control reached 50 ms in those windows. The tick 612 outlier from the short run did not recur at that tick.

**Uphill.** Both long Donington runs had a 37.50 ms display interval tagged at tick 3056, before switching from bonnet to cockpit at tick 3061. Both acquisitions took less than 0.04 ms. The next Temporal GPU start was about 30 ms after the previous start, while the Temporal command itself took about 2 ms. Subsequent gaps between GPU starts recurred roughly every 120 frames, matching the maximum lifetime of the filtered daylight probe.

**Metal System Trace.** In a separate control run on Donington, attach Xcode 26.3 at tick 2780 for eight seconds. Exclude that run from FPS comparisons because attaching perturbed frame times. Import the raw Apple trace with the same template and export `metal-gpu-intervals`. Select active intervals for the game. Match the clock offset with a MetalFX sample, then check every mid-processing start and duration. All 477 matched within 0.01 ms. On this system the command buffer timer measures **only MidProcessing**. Median active intervals were 1.23 ms for PreProcessing, 1.92 ms for MidProcessing and 1.68 ms for PostProcessing. The latter can appear in the next trace frame. These spans can overlap other work.

| GPU frame | Tick at MidProcessing | Radiance, ms | Irradiance, ms | Time between MidProcessing starts, ms |
| ---: | ---: | ---: | ---: | ---: |
| 166 | 3058 | 7.50 | 6.22 | 26.49 |
| 286 | 3193 | 10.61 | 6.30 | 31.44 |
| 406 | 3326 | 6.48 | 5.45 | 30.79 |
| 526 | 3465 | 9.47 | 5.90 | 31.98 |

The only four radiance and irradiance pairs in the capture ran exactly 120 frames apart. The first pair preceded cockpit entry at tick 3060. This supports a periodic cost from refreshing the cached sky. The capture cannot identify every outlier in other runs.

**Next experiment.** Split specular and diffuse filtering over successive frames from a single frozen mip chain. Start ahead of expiry, keep the current lighting until both replacement maps are complete and swap them together. Fall back to the full update on discontinuities or missing resources. Compare long display intervals on hills and camera cuts, across refresh boundaries, with the original kernels and matched images. Even removing 15 ms once per 120 frames would save only 0.125 ms on average. For sustained cockpit FPS, profile transparent materials and the separate Temporal pre- and post-processing stages alongside the live mirror.

#### Desktop sky cache and split lighting updates

**Scope.** G473 now also applies on Windows with DX12 or Vulkan. The main race camera must have a generated atmospheric environment map, one sun and no lighting timeline. Native resolution and DLSS can both qualify. G513 later removed the MetalFX requirement on macOS. Other cameras, Android and Linux keep their previous paths. The cache is for the sky used in shading. It does not freeze reflections of the track or the visible sky. Only the macOS measurements below justify the two additional macOS defaults.

**Extension (F1743).** Linux with Vulkan uses the cache as Windows does. The timeline and the single sun are no longer conditions: the cache compares every directional light, so a stopped day and night clock and a night track with two lights reuse the sky. With a running clock the sky is filtered again when a light has turned by 0.25° or changed by 1 % (F1755). `GRID_SKY_CACHE=trace` prints why a frame filters. Figures: [PERFORMANCE.md](PERFORMANCE.md), "GPU work outside the markers". macOS keeps the MetalFX requirement (row 618).

**Metal without MetalFX (G513, row 618).** The race view can now reuse its filtered sky at
native resolution and with bilinear scaling. The output scaler does not own the probe.
The query still requires one prepared atmospheric probe, the main race view and ready pipelines.
The same camera, lighting and age checks apply across scalers. [M4 results and controls](GRAPHICS_AA_BENCHMARK.md#effect-of-sky-lighting-reuse).

**Mac changes.** At the last reusable frame before regular expiry, freeze the mip chain and filter diffuse light into a private 32×32×6 RGBA16F texture (48 KiB). On the following frame, filter specular light from that chain and copy diffuse light to the live map before drawing the scene. The intermediate texture and bind groups must still match. If they change or movement exceeds the previous bounds, refresh both maps together. Changes of lighting or view identity invalidate history. Keep the existing kernels, sample counts and output formats. Count the staged source's age toward the next expiry. This spreads the periodic update, while steep climbs can still trigger a full refresh.

Also enable F943 mesh staging on macOS. Batch aligned writes in one buffer and copy the ranges to their final slabs before drawing. The staging buffer grows to the next power of two and persists. A copy before the first GPU marker means the reported GPU span alone cannot prove a reduction in GPU work.

**Controls.** Use a developer build. Set `GRID_SKY_CACHE=0` for full filtering on both platforms. The original `GRID_METAL_SKY_CACHE=0` remains a macOS fallback when the new switch is absent. Leave caching on and set both `GRID_METAL_STAGE_SKY=0` and `GRID_MESH_STREAM_COPY=0` for the previous macOS behaviour. Omit either zero to test just that change. Check `metal_sky_cache active=true`, `metal_sky_cache staged=true` and `mesh_stream_writes`. The latter counts queue writes, not GPU copies or bytes.

**Windows follow-up.** With the same release executable, run both BMW races from slot 12 in Enhanced on DX12 and Vulkan where available. Compare default versus `GRID_SKY_CACHE=0`, then reverse order. Repeat at native resolution and with DLSS on supported hardware. Confirm the selected backend, `sky_cache active=true` only with reuse, unchanged resolution and camera, and matching final pose. Check the first cockpit view, look-backs and lighting continuity on climbs. Compare CPU, GPU and actual presentation intervals with the same markers, and compare matched screenshots separately. Verify timeline lighting still updates. Windows GPU performance and image quality have not been measured here.

**Mac measurement protocol.** Merge `04b80f65`, one locked release with temporary controls (`8d8c5dbf60c9`), M4, macOS 15.7.7, AC, Rust 1.99.0, Bevy 0.19.1, wgpu 29.0.4. Use the G476 display callbacks and G475 camera schedule. Fullscreen, sound off, BMW 320si plus 11 opponents, Enhanced, Temporal 1512×945 → 3024×1890 before Type2, FIFO latency 2. Use `settings/race.ini` and `settings/race-istanbul.ini`. No simultaneous builds, screenshots or Xcode capture during timings. Background browser and system services varied. Thermal state unknown. Each short run had 1,810 ticks, each long run 5,400. Compare consecutive display times tagged within ticks 500 through end minus 50. No missing IDs, focus losses or invalid GPU windows in the paired data. Poses matched by track and length. Average CPU and GPU counters over 20 or 77 one-second windows per run.

**What the earlier FPS screen missed.** Revisit the developer controls for splitting the view encoder and batching mesh writes. The former had shortened submission in the Spatial study. Also time a separate cache of Type2 bindings after Temporal, reuse of optical seed and merge bindings, and the staged sky update. The split trial enabled all three existing split points on Temporal. The other binding caches were bounded and keyed by the actual resources. The following short runs isolate one change at a time. Each cell gives Donington / Istanbul Park.

| Change | Display FPS | Mesh preparation, ms | Submit, ms | Acquire, ms | CPU cores used |
| --- | ---: | ---: | ---: | ---: | ---: |
| Control | 57.30 / 56.89 | 2.01 / 2.65 | 4.25 / 4.26 | 2.26 / 3.67 | 2.13 / 2.15 |
| Split view encoder | 57.50 / 56.72 | 2.16 / 2.69 | 2.94 / 2.46 | 2.79 / 4.97 | 2.20 / 2.21 |
| Batched mesh writes | 57.20 / 56.73 | 1.37 / 1.88 | 4.17 / 4.22 | 2.25 / 4.35 | 2.07 / 2.11 |
| Staged sky | 57.26 / 56.77 | 1.98 / 2.63 | 4.25 / 4.33 | 2.33 / 3.34 | 2.13 / 2.18 |
| Type2 bindings | 57.30 / 56.77 | 2.05 / 2.62 | 4.21 / 4.48 | 2.32 / 3.10 | 2.11 / 2.16 |
| Optical bindings | 57.73 / 57.36 | 2.06 / 2.60 | 4.14 / 4.22 | 2.45 / 3.29 | 2.12 / 2.16 |

All five together reduced submission but lost display throughput against a separate control (57.14 → 56.69 and 56.99 → 55.15). CPU use increased on both. Adding the optics cache to just the two selected changes moved display FPS by +0.01 and −0.10 on Donington and −0.07 and −0.07 on Istanbul in two short pairs. One Istanbul run with that cache showed 79 and 83 ms intervals on return from a look-back. This did not repeat, so attribution is uncertain. Keep the existing command boundaries, transparent replay and Type2 bindings.

**Selected pair.** Staged sky plus mesh batching. Reverse order between short pairs, then run one long pair per track with the control first on Donington and last on Istanbul. The final column measures p99 spacing between GPU starts of MetalFX MidProcessing, including intervening work. It does not time the kernel. The three internal MetalFX stages remain unchanged.

| Track | Display FPS | CPU mesh work, ms | CPU cores used | Display p99, ms | Intervals over 33⅓ ms | MidProcessing spacing p99, ms |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Donington short 1 | 57.37 → 57.26 | 2.06 → 1.32 | 2.13 → 2.06 | 25 → 25 | 2 → 0 | 28.20 → 22.66 |
| Donington short 2 | 57.24 → 57.53 | 2.01 → 1.36 | 2.11 → 2.06 | 25 → 25 | 1 → 1 | 28.50 → 23.01 |
| Donington long | 58.03 → 58.63 | 2.19 → 1.39 | 2.24 → 2.16 | 29.17 → 25 | 10 → 3 | 28.01 → 22.67 |
| Istanbul short 1 | 56.29 → 56.51 | 2.77 → 1.86 | 2.18 → 2.11 | 29.17 → 29.17 | 1 → 1 | 27.28 → 24.81 |
| Istanbul short 2 | 56.81 → 57.00 | 2.66 → 1.86 | 2.16 → 2.10 | 29.17 → 25 | 3 → 0 | 27.28 → 24.26 |
| Istanbul long | 58.34 → 58.48 | 2.01 → 1.39 | 2.09 → 2.05 | 25 → 25 | 3 → 4 | 26.15 → 23.22 |

Long forward cockpit display FPS rose from 53.47 to 55.23 and 53.36 to 54.21. p99 drawable-ready to display fell from 45.19 to 42.61 ms and 45.32 to 43.87 ms. These are not input latency measurements. No interval rounded to 50 ms in the 86 trial or 86 control event windows (15 changes and 28 look-back or return events per run, same event bounds as G476). The worst trial windows reached 41.67 and 37.50 ms. Late intervals outside those windows still occur. Across all six pairs CPU usage, mesh time and p99 spacing improved. Small average FPS differences alone would be inconclusive.

**Image check.** Repeat the G475 single-step protocol. Use the ten original ticks plus 645–695 on Donington and 650–670 on Istanbul. Match eye, car, camera, tick and alpha 1.0. Exclude the top 400 rows to avoid a performance overlay in one control and the last two rows for complete 8×8 tiles. Median luminance SSIM was 0.98977 over 61 pairs and 0.99109 over 31. Two controls on the shorter tick list gave 0.99099 and 0.99816. The largest mean brightness differences were 1.45 and 1.13 levels out of 255, during look-back and smoke. The largest consecutive mean brightness steps on the bonnet sequences were 0.82 → 0.83 and 0.19 → 0.21, away from the traced publications near ticks 676 and 662. No obvious lighting jump, missing meshes or loss of detail in the reviewed frames. These are finite samples with different Temporal histories.

**Final executable.** After removing temporary instrumentation, run release `27a848b94e73` for 1,850 ticks in both configurations on each track. With `GRID_CAMERA_PRESSES=2,0.75` the wall clock gave 8 → 7 camera changes on Donington and 8 → 8 on Istanbul. Treat these runs as smoke checks only. All four reported active reuse and only the defaults reported staged lighting. Final poses matched. Across 21 one-second windows per run, average mesh queue writes per frame fell from 174.57 and 174.64 to one. CPU mesh times fell from 2.12 to 1.34 ms and 2.65 to 1.83 ms. The display comparisons above use the fixed event schedule instead.

#### Lighting updates on elevation changes

**Why the spikes repeat.** G477 splits the regular refresh after 119 skipped frames, but a hill can move the viewer 4 m in only 50–70 frames. A nine-second Metal System Trace of the Donington control showed both convolutions in the same GPU frame near ticks 1502, 1558, 1641 and 1697. The two active intervals in each such frame ranged from 5.52 to 8.53 ms apiece. Individual GPU intervals can overlap other work. The original periodic split was still active at 1263–1264 and 1410–1411.

**Change.** Core3d renders the raw sky after the filter. Its next source position is therefore already known. While the previous source is still within the cache bounds, check the current eye against the last filtered source. If that cube would expire on the next frame and the last step was small enough, stage diffuse lighting now. Publish both maps together on the next frame after the existing key, binding and displacement checks. This uses a source one frame older at the crossing. It keeps both the 4 m vertical and 128 m total limits and the 119-frame limit. No prediction of player motion. A jump too large for staging still triggers the full update. Only macOS with G477 staging enabled receives this change. Windows keeps its existing cache policy.

**Reproduction.** Compare against `45ee624c`, with staging on in both builds. Disabling staging also disables the G477 periodic split and would change the control. Use the G477 M4 setup and G476 presented handler, Rust 1.99.0, Bevy 0.19.1, wgpu 29.0.4, Xcode 26.3, macOS 15.7.7 on AC. BMW 320si from slot 12 of 12, Enhanced, Temporal 1512×945 → 3024×1890, packed Type2, fullscreen, muted autopilot, FIFO latency 2. Change cameras at 180 + 360n and look back during [360 + 360n, 420 + 360n). No profiler, screenshots or compiler during timing. A temporary branch switch selected the new spatial trigger in release `18c2ac37de8c`. Log each whole, stage and publish decision with the adjacent simulation tick. Compare positive intervals between consecutive Metal drawable IDs from tick 500 through end minus 50. Exclude equal timestamps (0–3 per long run). Camera windows include seven ticks before through 62 after each event. No lost focus or bad or lost GPU windows in the eight long runs. Final poses matched per track.

**Long pairs.** Four 5,400-tick runs per track, 77 one-second windows each. Trial first on Donington and last on Istanbul in pair 1, then reverse both orders. The background column is the approximate average CPU percentage of other processes sampled every three seconds, including startup. Node, browser and system activity varied substantially. No recorded thermal warning. Treat the results as evidence about repeated stalls at height crossings. Average FPS gains did not survive the order reversal.

| Circuit and pair | Background % | Display FPS | Forward cockpit FPS | Display p99, ms | Intervals over 33⅓ ms | Whole / staged updates |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Donington 1 | 287 → 135 | 55.36 → 58.22 | 49.44 → 54.42 | 33.33 → 25 | 13 → 2 | 15 / 26 → 0 / 42 |
| Donington 2 | 162 → 213 | 57.86 → 57.21 | 53.73 → 53.02 | 25 → 29.17 | 7 → 6 | 10 / 31 → 0 / 41 |
| Istanbul 1 | 163 → 142 | 56.63 → 57.54 | 51.77 → 52.48 | 29.17 → 25 | 16 → 2 | 24 / 21 → 0 / 46 |
| Istanbul 2 | 197 → 205 | 56.95 → 56.58 | 52.30 → 51.98 | 25 → 29.17 | 6 → 6 | 22 / 23 → 0 / 45 |

**Height crossings.** Select the steep sections identified in the short traces, ticks 1440–1730 on Donington and 1320–1620 on Istanbul. Record the peak spacing between GPU starts of MetalFX MidProcessing from two ticks before through six ticks after each whole or stage decision. Average those peaks per run (4, 4, 4 and 5 events in each arm, in table order). This includes intervening work. It does not measure the duration of a MetalFX kernel. Also check the entire fixed section independently of update timing.

| Circuit and pair | Mean peak spacing near updates, ms | Section p99 GPU start spacing, ms | Section p99 display, ms |
| --- | ---: | ---: | ---: |
| Donington 1 | 32.90 → 23.91 | 33.48 → 23.83 | 33.33 → 25 |
| Donington 2 | 30.63 → 23.96 | 31.50 → 24.16 | 33.33 → 29.17 |
| Istanbul 1 | 30.49 → 25.05 | 31.47 → 26.19 | 33.33 → 33.33 |
| Istanbul 2 | 28.99 → 24.54 | 29.48 → 25.11 | 29.17 → 29.17 |

In five additional 1,810-tick pairs, the same mean peak statistic improved in each pair (Donington 29.00 → 24.30 and 31.57 → 24.00, Istanbul 31.64 → 25.03, 31.85 → 26.70 and 29.40 → 25.68). A heavily loaded Istanbul trial still had a worse section p99. In the eight long runs, intervals between GPU starts over 26 ms fell in each pair (101 → 21, 28 → 22, 60 → 21 and 37 → 25).

**Camera stalls remain.** Across 172 event windows per arm the number of display intervals over 33⅓ ms fell from 29 to 9, but intervals rounding to at least 50 ms rose from 3 to 4. The worst trial gap was 66.67 ms near the Istanbul change requested at tick 4140. No lighting refresh occurred within 40 ticks. The nearby engine hitch spent 41.09 ms on the main thread with 1.60 ms of main-thread CPU time and 23.34 ms elapsed in fixed updates. Inspect scheduling and fixed-step waits here. The trace cannot assign the delay to camera work.

**Other trials.** Use `ee82da787ac8` for the first 1,810-tick screen. On clean cockpit panes branch around the cracked texture and a reflection multiplied by zero. Separately distribute the same 1,024 diffuse samples across eight lanes and reduce in workgroup memory. For MetalFX, alternate the reconstructed output between the existing float targets when using a packed grade. Keep a single scaler, its history, pixel formats and input textures. Each row gives Donington / Istanbul Park. Use these single runs only to select repeat trials.

| Variant | Display FPS | Forward cockpit FPS | Engine GPU span, ms |
| --- | ---: | ---: | ---: |
| G477 | 57.12 / 56.63 | 52.87 / 53.22 | 12.91 / 14.36 |
| Clean pane | 57.26 / 56.97 | 52.57 / 53.57 | 12.99 / 14.41 |
| Eight lanes | 57.28 / 57.19 | 52.59 / 53.50 | 12.75 / 14.28 |
| Alternate float targets | 57.50 / 57.14 | 52.76 / 53.78 | 12.96 / 14.27 |
| All three | 57.89 / 56.11 | 53.38 / 53.08 | 12.47 / 14.09 |

The first Istanbul control included a 133.33 ms interval near tick 1714. A nearby engine hitch spent 87.3 ms encoding and 33.4 ms submitting commands. The gap did not repeat at that tick. Repeat the combinations with the new spatial trigger in `18c2ac37de8c`. With just that trigger, display FPS was 56.98 / 54.99. Adding the clean pane gave 55.76 / 57.46. Adding all three gave 57.68 / 55.93. Background load changed during these trials. No consistent independent gain justified carrying any of the three into the final patch.

**Separate GPU capture.** On Donington, attach Metal System Trace for nine seconds near tick 995 in the control and for four seconds near tick 1160 with all four changes. In the exported `metal-gpu-intervals` table, select active compute intervals for grid-app. Match the clock offset to the MetalFX command callback. The 488 and 237 matched MidProcessing starts cover ticks 1202–1796 and 1371–1661 respectively. Median PreProcessing / MidProcessing / PostProcessing durations were 1.27 / 1.86 / 1.70 ms and 1.19 / 1.90 / 1.71 ms. The windows differ, and Xcode perturbs scheduling. These captures establish the stage boundaries only. In the combined trial the refresh near tick 1502 split across ticks 1502–1503 and the one near 1558 split across 1558–1559. The median summed fragment duration of lamp-labelled passes in the sampled forward cockpit frames was 3.33 → 3.40 ms. Those passes include adjacent transparent draws. Keep both MetalFX and cockpit shaders unchanged.

**Image checks.** Use `GRID_MAX_TICKS_PER_FRAME=1`, `GRID_TICK_INTERPOLATION=0` and `GRID_WINDOW_SHOT_TICKS=90,235,455,675,925,1120,1260,1270,1300,1325,1350,1375,1390,1400,1430,1460,1485,1505,1510,1525,1545,1565,1580,1590,1607,1610,1620,1645,1680,1700,1740` on both circuits. Match the tick, alpha 1.0, eye position and rotation, camera and car pose. As in G477, exclude the top 400 rows because one run displayed the performance overlay, and the bottom two rows for complete 8×8 tiles. Median luminance SSIM over 31 pairs per track was 0.99236 and 0.99157. The largest mean brightness offsets were 4.10 and 2.75 levels out of 255 at tick 1460 during a look-back. Repeat Donington with `GRID_WINDOW_SHOT_TICKS=1435,1440,1441,1445,1450,1455,1458,1459,1460,1461,1462,1465,1467,1468,1469,1470,1471,1472,1473,1474,1475,1476,1477,1478,1479,1480,1481,1482,1483,1484,1485,1486,1487,1488,1489,1490,1495,1500,1505,1535,1540,1541,1542,1543,1544,1545,1546` in control, trial, control order. At that tick the difference was 0.75 between variants and 1.77 between controls. Median SSIM over the extra 47 pairs was 0.98974 compared with 0.98975 for the two controls. The largest mean offsets were 1.11 and 2.48 respectively. No obvious lighting discontinuity or loss of detail in the frames reviewed. This does not establish equivalence across all lighting conditions.

**Final executable.** Rebuild without the tick driver, callbacks and trial variants. Run release `c102474f8f8b` with `GRID_CAMERA_PRESSES=2,0.75` for 1,810 ticks on both circuits. Both runs completed with Temporal and packed grading, active reuse and staged updates. Final poses matched the corresponding short trials. The wall-clock camera schedule differs, so these checks are excluded from the timing comparisons.

**Next.** Trace thread scheduling around the fixed step and render submission when display intervals exceed 50 ms, using matching system load and no profiler for timing. Isolate the different transparent draws inside the cockpit span before changing blending or the mirror. No evidence here of a sustained 60 FPS or a faster MetalFX kernel.

#### Fixed schedules and cockpit glass on Apple M4

**Test setup.** Base `69f1c8c5`, release `a2ebf2308139` with local measurement switches, Rust 1.99.0, Bevy 0.19.1, wgpu 29.0.4, macOS 15.7.7, AC power. Same BMW races and display setup as G477. Use 11 opponents, last slot, muted autopilot, Enhanced, MetalFX Temporal, 1512×945 to 3024×1890, fullscreen FIFO latency 2, automatic pacing. Change camera at tick 180 and every 360 ticks thereafter. Look back for 60 ticks starting at 360 and every 360 ticks thereafter. Both orders used identical final car poses and velocities per track and run length. No unfocused, invalid or lost GPU windows in the measured sections.

**Screen.** One 1,810-tick run per cell, displayed FPS from positive presentation intervals of consecutive drawables at ticks 500–1760. Run top to bottom on Donington and reverse on Istanbul Park. S runs the fixed schedules with Bevy's single-threaded executor. P skips the unused standard lighting result on authored cockpit panes. R suppresses raw atmosphere cube generation within 0.25 m vertically and 8 m of the previous raw source, away from filter expiry and movement limits.

| Change | Donington | Istanbul Park |
| --- | ---: | ---: |
| Control | 57.68 | 56.75 |
| S | 55.13 | 56.14 |
| P | 58.95 | 57.21 |
| R | 56.54 | 56.18 |
| S + P + R | 57.57 | 56.05 |
| Diagnostic only, constant zero authored glass output | 57.57 | 55.80 |

R omitted 890 / 834 raw writes in the sampled sections but neither CPU time per tick nor whole-frame GPU time improved consistently. R also complicates the last valid source on a sudden cut. Keep that cube live. The constant-output diagnostic retained the render passes. It did not isolate per-draw GPU duration. The transparent marker includes adjacent draws and varies with frame pacing. Make no claim for individual Metal shader milliseconds.

**Long confirmation.** For each track compare control, S and S + P over 5,400 ticks. Run the trials in reverse order in the other round. Donington started with S + P and Istanbul with control. Select ticks 500–5350. Cockpit FPS includes forward head-cam intervals only. For fixed milliseconds per tick divide total fixed-loop wall time by ticks advanced, including catch-up frames. Fixed p99 uses only frames that advanced one tick. Report control / S / S + P throughout.

| Circuit and round | Display FPS | Forward cockpit FPS | Fixed ms/tick | Fixed p99 ms | Display p99 ms |
| --- | --- | --- | --- | --- | --- |
| Donington 1 | 58.08 / 58.73 / 58.65 | 54.28 / 54.82 / 56.22 | 1.694 / 1.582 / 1.526 | 3.064 / 2.896 / 2.903 | 29.17 / 25 / 25 |
| Donington 2 | 57.73 / 58.39 / 58.51 | 54.09 / 54.77 / 56.77 | 1.733 / 1.587 / 1.650 | 3.285 / 2.844 / 2.957 | 33.33 / 25 / 25 |
| Istanbul 1 | 57.58 / 57.79 / 58.36 | 53.77 / 53.09 / 56.20 | 1.535 / 1.419 / 1.445 | 2.772 / 2.423 / 2.494 | 25 / 25 / 25 |
| Istanbul 2 | 57.40 / 57.49 / 57.58 | 52.21 / 53.13 / 55.33 | 1.527 / 1.415 / 1.419 | 2.936 / 2.520 / 2.539 | 33.33 / 30.88 / 33.33 |

**Interpretation.** S alone shortened fixed wall time in all four long pairs. Four individual ticks in the controls exceeded 6 ms. The main thread consumed only 0.07–0.16 ms during those ticks while FixedUpdate slot 6 occupied 4.34–7.63 ms. No such ticks occurred with S or S + P. This includes worker execution and scheduling waits and does not establish a reduction in total CPU consumption. Average process CPU actually rose slightly with S + P. The GPU markers also showed no uniform whole-frame saving. P raised cockpit FPS over S in all four long comparisons. The pacing policy can switch between a 60 Hz target and vsync. Average display FPS remains below 60.

**Camera events.** Across four runs per arm, include ticks −7 through +62 around each of 15 changes and 28 look-back or return events per run. Count intervals over 33.34 ms. Camera changes gave 6 / 8 / 4 and reverse or return gave 21 / 12 / 10. Worst camera change was 41.67 ms for all three arms. S + P had one 50 ms interval near Istanbul tick 4060, in chase view after returning from look-back. No other arm reached 50 ms in those windows. The cause remains open. Between zero and two invalid or non-increasing display intervals per run were excluded.

**Scope and controls.** Only macOS races use serial fixed schedules by default. Existing parallel computations inside systems stay enabled. Use `GRID_FIXED_SERIAL=0` in a developer build for the old scheduler. Explicit `perf_test` configurations keep their own executor policy. All platforms use the authored glass path when available. Preserve masked alpha discard, dither, cracked glass, dirt, blending and the standard fallback. The timing prototype selected the executor during setup and tested blended panes. Production selects it in PreStartup and explicitly retains alpha discard on masked variants.

**Additional pairs and release decision.** Repeat control and S + P without S alone on Donington (trial first) and Istanbul (control first, then trial first). A fifth Istanbul pair ran control first with a separate background sampler. Same tick ranges. The table shows control → S + P. The last column counts display gaps above 33.34 ms in all 43 event windows.

| Pair | Display FPS | Forward cockpit FPS | Fixed ms/tick | Fixed p99 ms | Display p99 ms | Long gaps |
| --- | --- | --- | --- | --- | --- | --- |
| Donington 3 | 57.40 → 58.68 | 53.45 → 56.00 | 1.754 → 1.629 | 3.378 → 2.972 | 25 → 25 | 4 → 1 |
| Istanbul 3 | 58.04 → 56.59 | 53.73 → 53.97 | 1.537 → 1.376 | 2.852 → 2.418 | 25 → 33.33 | 4 → 14 |
| Istanbul 4 | 56.90 → 56.62 | 53.33 → 53.47 | 1.511 → 1.432 | 2.904 → 2.510 | 29.17 → 33.33 | 3 → 19 |
| Istanbul 5 | 54.48 → 54.77 | 50.44 → 50.05 | 1.594 → 1.516 | 3.223 → 2.730 | 29.17 → 29.17 | 6 → 5 |

Istanbul 4 had 12 coincident display times in the trial. Its control had a 125 ms interval and a nearby main frame of 113.77 ms with just 1.18 ms of main-thread CPU. In pair 5, sampling process CPU every four seconds from launch through exit gave median Spotlight use of 2.47 → 1.00 logical cores and all processes outside the game of 7.56 → 7.24 cores. The earlier pairs lack continuous external load data. Two extra Istanbul S-only runs gave 55.93 and 54.78 FPS, P-only 54.12 and 54.11. Two other runs in that block both launched the clean executable, so neither counts as a comparison.

Across **all eight pairs**, fixed wall time and single-tick p99 improved in eight, cockpit FPS in seven, display FPS in six. Average GPU marker time was 13.03 → 12.76 ms on Donington and 14.13 → 13.93 ms on Istanbul. These markers cannot isolate specific draws. Mean process CPU in cores was 2.20 → 2.22 and 2.10 → 2.10. Average display FPS was 57.74 → 58.61 and 56.88 → 56.78. Gaps above 33.34 ms near changes and reversals went from 18 to 5 on Donington and **26 to 48 on Istanbul**. Keep this as a review candidate pending an Istanbul pacing check. Re-test the four configurations at matched external load. Trace 60 Hz pacing transitions and drawable acquisition alongside the fixed loop, then test with audio enabled before rollout. Do not infer the cause from a single long frame.

**Image and integration checks.** Use the G478 screenshot list and same single-step and pose checks, separately from timing. All 93 pairs matched tick, car and camera. Median 8×8 luminance SSIM excluding the top 400 and bottom two rows was 0.9910 and 0.9922 in the two Donington comparisons and 0.9916 on Istanbul. The largest mean luma difference at Donington tick 1460 during look-back fell from 7.03 to 1.56 levels on repeat. Two S + P repeats differed by 7.01 there. Forward cockpit differences in the first two circuits were at most 0.61 levels. No evident loss of detail or missing glass in the reviewed frames. These samples do not cover every material, damage state or platform.

Clean release `302d733e84a9` completed 1,810 ticks on each track with `GRID_CAMERA_PRESSES=2,0.75`. Both logged four serial fixed schedules, active Temporal, three cockpit panes and the same final pose as the timing build. Those wall-clock camera events are smoke checks only.

#### Windows and Android follow-up for row 515

Start with the G477 Windows protocol above. Keep the existing parallel finish enabled in both arms. Run native DX12 and Vulkan separately, then repeat with DLSS on supported hardware. Check an uncapped CPU-limited case and a GPU-limited case with identical presentation settings within each pair. Record `cpu_other` alongside `cpu_load` on Windows (F1614) and compare samples with similar background load. Use actual display intervals (for example PresentMon on Windows), camera-event tails, thread CPU and wall times, GPU durations, memory and matched frames. Reverse the order. Do not equate time moved from submit into acquire with work saved.

1. **G463 first on Windows.** `GRID_METAL_SPLIT=1` opts into the three-boundary Spatial experiment on macOS. Setting it on Windows does nothing. Prototype a developer switch for the primary race view only, in `frame_split::view_marker` and the vendored `ViewEncoder::split_for_parallel_finish`. Split before main, transparent and post, separately and together. Preserve queue order and the single submission. Verify encoder counts and compare finish, submit, acquire and render-thread CPU. Watch the first cockpit view, look-back and return with the driver cache cold and warm.
2. **Transparent replay second.** Profile seed and merge group creations by pass and resource generation before reintroducing a bounded cache. Count hits, churn and retained memory. Check stock fallback, sample count changes, damage, cockpit, resize, a second race and device recreation. Compare at high opponent density. G477's promising single comparison did not repeat with the selected pair.
3. **Type2 last.** First confirm that the selected backend actually runs the relevant grade path. The earlier post-Temporal experiment was specific to MetalFX. Instrument the analogous active Windows path before adding a cache. Alternate input and output views, change resolution and reset history. Require stable group lifetimes and a repeatable saving. Neither rejected binding cache is a shipping switch.

On Android first log the active quality preset, generated probes, crowd and upload paths. Test only work the device actually performs. Compare sustained runs at matched temperature and refresh rate on Adreno and Mali where possible. Check bandwidth, memory pressure and thermal throttling alongside frame tails. Keep platform defaults unchanged until native validation.

#### Istanbul Park frame delivery with Temporal

**Protocol.** Revisit G479 on an M4 on AC, macOS 15.7.7, Rust 1.99.0, Bevy 0.19.1, wgpu 29.0.4. Base `70d65a7f`, locked arm64 release. Screening build `20496bda60e0`, command split and long trials `edadda9337ba`. Use the muted G479 BMW races with 11 rivals from slot 12, Enhanced, Temporal with packed Type2 at 1512×945 → 3024×1890, fullscreen, 120 Hz, FIFO latency 2 and automatic pacing. Drive 5,400 simulation ticks on autopilot. Request a view change at 180 + 360n and reverse for 60 ticks from 360 + 360n. That gives 15 switches and 28 reverse or return events per run.

Temporary instrumentation recorded drawable IDs, acquisition and Metal presented times, GPU command buffer intervals for Temporal MidProcessing, the fixed loop, sleep requests and a tick tag. Filter to ticks 100–5350, order by drawable ID and measure intervals between successive distinct positive presentation times, bridging missed reports. Display FPS is 1000 divided by mean interval in ms for ticks 500–5350. Count intervals over 33.34 ms in the union of windows from seven ticks before to 62 after each request, including the first changes before tick 500. A camera window is an association. It cannot establish the cause. Track other processes' aggregate CPU every three seconds, including the compositor. Report the mean of per-run medians in logical cores.

**Two different stalls.** In the first Istanbul early-finish trial all five intervals over 33.34 ms contained two MidProcessing starts, 15.7–17.5 ms apart. Acquisition resumed within 0.24–0.40 ms after presentation. At tick 489, for example, the 37.50 ms gap contained starts at +8.78 and +25.99 ms. The next GPU start came 18.32 ms *after* presentation. Its 29.83 ms spacing includes the preceding drawable wait. Some gaps recur about 5.06 s apart even with both G479 changes off or engine GPU markers disabled. Disabling display sync gave ten zero presentation timestamps in one run. Its apparent 31.70 ms maximum rose to 38.27 ms when bridging missing samples. Keep FIFO.

Longer stalls included a 75 ms gap at tick 2940 in the second Istanbul control (main 48.28 ms wall, 2.42 ms CPU, fixed 1.52 ms) and 95.83 ms near tick 1502 in the fourth (render 113.92 ms wall, 2.70 ms CPU, submit 46.6 ms, present 55.7 ms, external CPU sample 4.84 cores). Neither supports blaming the fixed loop. A separate six-second Xcode Metal System Trace matched 349 MidProcessing starts at ticks 1306–1721. One 39.56 ms spacing included a 14.67 ms interval without labelled game GPU work. Lighting convolutions still cost several milliseconds on hills. Do not equate start spacing with filter cost or extrapolate profiler throughput.

**Screening.** In 1,980-tick Istanbul runs, dropping to latency 1 yielded 27.35 FPS. Disabling automatic pacing gave 56.33, suppressing its wait corrections 56.45 and bounding them 56.62. Different compute thread counts, skipping selected raw sky updates and finishing commands asynchronously failed to show a reliable overall benefit. No changes to those policies. In the 5,400-tick isolation runs, the original glass with serial schedules gave 53.09 forward cockpit FPS and the new glass with the old scheduler gave 55.92. Splitting before both opaque and transparent draws reduced submit to 2.50 ms but raised acquire to 5.63 ms and produced 11 long camera intervals in three Istanbul runs. Moving both finishes onto the async pool produced eight in two. Avoid those combinations.

**Screened change.** With MetalFX Temporal and packed Type2 on the primary view, close the shared encoder immediately before the transparent marker. Let Bevy finish it with the other sections at the existing join. Preserve draw order, render passes, sampling, target formats and queue submission. In a developer build set `GRID_METAL_SPLIT=0` for the previous path. Spatial still needs `GRID_METAL_SPLIT=1` for its three cuts. Float-only Temporal stays unsplit. This is separate from F1619's early finish on Windows.

All long screening controls and the single-cut trials are below. Each row gives the mean per run, except counts and worst intervals. The controls include one Donington run with a local log reader briefly using another core. Omitting it gives 58.54 FPS, 11 camera gaps in four runs. “Original” disables both G479 changes within the same executable. “Before” keeps both. “Main pass” splits before opaque draws instead of before transparency.

| Track | Variant | Runs | FPS | Cockpit FPS | Submit / acquire ms | GPU span ms | Other cores | Camera gaps >33.34 ms | Worst camera ms | All gaps ≥50 ms |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Istanbul | Original | 3 | 57.46 | 52.81 | 4.03 / 4.15 | 14.08 | 2.06 | 12 | 41.67 | 1 |
| Istanbul | Before | 5 | 58.18 | 55.65 | 4.05 / 3.17 | 13.61 | 1.53 | 16 | 95.83 | 5 |
| Istanbul | Main pass | 3 | 58.64 | 56.30 | 2.73 / 3.86 | 13.87 | 1.14 | 7 | 41.67 | 0 |
| Istanbul | Transparent | 3 | 58.26 | 56.39 | 3.20 / 2.34 | 13.62 | 1.45 | 6 | 41.67 | 0 |
| Donington | Before | 5 | 58.41 | 55.99 | 4.25 / 2.46 | 12.77 | 1.51 | 12 | 41.67 | 0 |
| Donington | Main pass | 2 | 58.83 | 56.62 | 2.92 / 2.60 | 12.81 | 1.22 | 7 | 41.67 | 0 |
| Donington | Transparent | 3 | 58.57 | 56.47 | 3.50 / 2.28 | 12.82 | 1.61 | 3 | 41.67 | 2 |

The transparent cut shortened the submit stage without a corresponding increase in mean acquisition here. It did not lower total process CPU (2.12 → 2.15 and 2.24 → 2.28 cores) or engine GPU time. Two 50 ms intervals outside camera windows on Donington warrant further testing. Do not treat the small whole-run FPS difference or a particular maximum as repeatable. Restricting Istanbul to median external load below 1.5 cores leaves eight long camera gaps in three controls and six in two trials. The initial increase in G479 did not reproduce consistently, and these runs do not establish that the rare stalls are gone.

**Images.** Repeat the G478 list in separate single-step runs on the screening build. All 62 pairs matched tick, alpha 1, camera and car pose. Median 8×8 luminance SSIM excluding the top 400 and bottom two rows was 0.99309 on Istanbul, 0.99158 on Donington. Largest mean luminance offsets were 0.60 and 0.25 levels out of 255. No missing glass or visible detail loss in reviewed samples including the lowest-scoring pairs (ticks 1325 and 1620). These checks cannot rule out every temporal artifact.

**Retest after integrating main through F1619.** Keep `GRID_VIEW_OVERLAP` unset (off on macOS). For each of two new executables compare `GRID_METAL_SPLIT=0` with the default twice per track. Reverse order between pairs and between tracks. First try the single transparent cut in all views (`f22942b55d2e`). Cockpit FPS improved in four of four pairs (Istanbul 55.50 → 56.27, Donington 56.02 → 56.67). Overall FPS moved from 58.27 to 58.16 and 58.76 to 58.51, respectively. Long camera gaps went from five to seven and eight to six. Drop the all-view policy.

**Final selection.** Use the interior actually being drawn (`Cameras::own_car`), so a pending change to the selected camera cannot switch encoder policy early. Exterior and bumper views keep their old command boundaries. Timing release `c47dc0e51bd0` used the same conditions as the final helper and local tick and timing hooks. Run trial first on Istanbul, control first on Donington, then reverse both. Check `enc_cbs` and `r_submit` in forward cockpit stats windows ending strictly between ticks 1340 and 1440 modulo 1800. Use the same stats window selection on both sides. Count only forward head-cam presentations for cockpit FPS. All runs had the same final pose and velocity per circuit and no focus loss or invalid GPU windows.

| Track | Display FPS | Cockpit FPS | Cockpit submit ms | Mean run p99 ms | Camera gaps >33.34 ms | Worst camera ms | All gaps >33.34 ms |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Istanbul | 57.88 → 57.74 | 55.06 → 55.24 | 4.29 → 3.64 | 27.08 → 25.00 | 8 → 4 | 58.33 → 41.67 | 16 → 7 |
| Donington | 58.54 → 58.46 | 56.39 → 56.48 | 4.84 → 3.72 | 25.00 → 25.00 | 1 → 2 | 37.50 → 37.50 | 5 → 4 |

Cockpit submit fell in all four pairs. The cockpit windows went from about ten to eleven command buffers while the exterior windows (500–1220 modulo 1800) remained near nine. Total CPU and GPU time were similar. External load on Istanbul was 2.07 → 1.16 cores in pair one and 2.82 → 2.81 in pair two. Camera gaps by pair went 2 → 2 and 6 → 2. On Donington the external figures were 1.10 → 1.17 and 1.06 → 1.19. Time from drawable acquisition to display at p95 rose there from 39.14 to 41.20 ms. The scoped win is shorter cockpit submission. Rare delays still occur and there is no demonstrated gain in overall FPS.

**Final image check.** Repeat the G478 frames with the interior policy. All 62 new pairs matched tick, alpha, camera and car pose. Median luminance SSIM was 0.99115 on Istanbul and 0.99119 on Donington. The largest mean offsets were 3.05 and 0.25 levels of 255. As in earlier studies, Istanbul's largest offset occurred looking back at tick 1460. Neither that pair nor the two lowest scoring pairs (return to chase at 1620) showed an obvious missing surface. The frame samples do not establish equivalence in motion.

**Next test.** At 60 FPS the frame budget is 16.67 ms. About 37% of displayed intervals still exceed 16.68 ms on each route. Match compositor scheduling and render-thread readiness to the presented timestamps across the roughly five-second disturbances. Compare an idle desktop with a measured busy desktop and record actual drawable latency. Separately profile the cockpit optical replay with the same encoder boundary before spending more CPU on parallel finish.

#### Mac frame scheduling and delayed Metal presentation

**Scope.** [G481](../log/G0481.md) extends the macOS race policy in [perf_test.rs](../crates/grid-app/src/perf_test.rs) to First, PreUpdate, Update and PostUpdate. Reuse the existing single-threaded main schedule selection at startup. Parallel queries within systems, physics workers, extraction and rendering remain separate. No change to rendering or simulation settings. In developer builds use `GRID_FRAME_SERIAL=0` for the previous fixed-only policy or `GRID_FIXED_SERIAL=0` to leave both sets alone. Explicit `perf_test` values keep their own policy.

**Diagnostic fix.** With `perf_test = main_single,render_single` on macOS, the render worker tried to access NSView during window creation. The single-threaded executor runs non-Send systems on its calling thread. Leave the outer Render schedule on its normal executor in both directions so Bevy can route surface creation to the main thread. The three inner schedules still accept the switch. Reproduced the startup panic with release `e37123633efb`, then completed 1,980 ticks with the same setting on Istanbul Park.

**Protocol.** Base `275aa18f`, G480 hardware, AC power and race protocol. Use Rust 1.99.0, Bevy 0.19.1, wgpu 29.0.4, macOS 15.7.7 and the locked arm64 developer release. Fullscreen BMW 320si, slot 12 of 12, muted autopilot, Enhanced, Temporal before packed Type2 at 1512×945 → 3024×1890, 120 Hz, FIFO latency 2 and automatic pacing. Use the same camera script, display timestamps, tick filters and event windows as G480. Temporary probes also record submission of the final Metal present command buffer, scheduled callback, GPU start and end and completed callback by drawable ID. Its GPU end is a queue marker. The submission-to-end span includes earlier work and waiting.

**Screening.** In release `65f62fd16019` compare control and `GRID_VIEW_OVERLAP=1` for 5,400 ticks. On Istanbul submit fell from 3.94 to 2.48 ms while acquisition rose from 3.52 to 5.74 ms. Both runs displayed 58.56 FPS. Donington moved from 58.61 to 58.73 FPS, with more external load in the trial. A 37.5 ms interval at tick 4021 occurred in both Donington runs just after looking forward again. It did not repeat reliably. One separate 50 ms interval at tick 215 had a GPU end only 15.2 ms after the preceding display. Presentation delay can also occur after GPU work completes. Short Istanbul trials with minimum-duration and scheduled presentation gave no clear gain.

In release `e37123633efb` try bypassing cracked-glass samples and the display-to-linear-to-display round trip for authored clean cockpit glass, starting the existing cockpit encoder finish early, then both. For 1,980 ticks, control / glass / earlier finish / both gave 58.18 / 57.51 / 57.25 / 56.63 FPS on Istanbul and 57.54 / 57.49 / 57.64 / 57.86 on Donington. Drop both changes. The existing `main_single` diagnostic cut process CPU cost per frame in four short pairs. On release `ba62ba2ee0d0` isolate First with PreUpdate, Update, PostUpdate and all four on top of G479. Only the combined change saved over 1 CPU-ms per frame on both tracks in this screen.

**Confirmation.** Same `ba62ba2ee0d0` executable, three 5,400-tick pairs per track. Trial first on Istanbul in pair 1 and on Donington in pairs 2 and 3. Each run recorded 15 camera changes and all 28 requested rear-view transitions within three ticks, identical final car pose and velocity per circuit, no focus loss and no invalid GPU windows. Estimate CPU-ms per frame by summing process CPU load × window frame count × mean frame time, divided by total window frame count for ticks 500–5350. This adds CPU time across threads. Display intervals and camera windows use actual presentation times. Average the per-run figures below, except for counts and maxima.

| Track | Process CPU-ms/frame | GPU marker ms | Display FPS | Forward cockpit FPS | Display p99 ms | Camera gaps >33.34 ms | Worst camera ms | All gaps >33.34 ms |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Istanbul Park | 36.29 → 34.80 | 13.81 → 13.84 | 58.30 → 58.23 | 55.88 → 55.74 | 25 → 25 | 7 → 8 | 41.67 → 37.50 | 7 → 10 |
| Donington | 38.16 → 36.51 | 12.60 → 12.65 | 58.59 → 58.71 | 57.03 → 56.82 | 25 → 25 | 5 → 2 | 37.50 → 37.50 | 5 → 3 |

CPU savings by pair were 1.10, 1.57 and 1.81 ms on Istanbul and 1.37, 1.89 and 1.69 on Donington. Display FPS changes were −0.01, −0.35 and +0.15 on Istanbul, −0.13, −0.13 and +0.60 on Donington. External CPU load was 1.05 → 1.07 and 1.02 → 1.07 logical cores. Acquisition-to-display p95 was 41.34 → 41.34 and 39.78 → 39.80 ms. Keep the CPU saving. No consistent display or GPU improvement. Rare gaps increased on Istanbul in aggregate. The event window also includes early changes before tick 500, so its counts are not a subset of the last column.

**Images.** Repeat the 31 G478 ticks per track separately with one tick per frame and interpolation off. All 62 pairs matched tick, camera, alpha and car pose. Median 8×8 luminance SSIM excluding the top 400 and bottom two rows was 0.99205 on Istanbul and 0.99156 on Donington. Worst SSIM occurred at tick 1620 on both. Largest mean luminance offsets were 3.15 and 0.76 levels of 255 at ticks 1460 and 1645 respectively. Reviewed these pairs without seeing missing surfaces or reduced detail. This sample cannot establish equivalence in motion.

**Final binary.** Rebuild without the local timing hooks, camera driver or experimental switches (release `b93bb2809b4c`). Complete 1,820 ticks on both circuits with `GRID_CAMERA_PRESSES=2,0.75`. Repeat Istanbul with `GRID_FRAME_SERIAL=0` and Donington with `perf_test = main_single,render_single`. Each run showed all five racing views and active Temporal. Final poses and velocities matched within each circuit. The logs showed eight schedules by default, four in the fixed-only control and three inner render schedules in the diagnostic.

**Next.** All 26 display gaps over 33.34 ms across both arms at ticks 100–5350 had a final GPU marker at least 25 ms after the preceding display. This does not isolate a shader. Trace the first and last command buffers of each submission around Istanbul returns at ticks 1140 and 1860 and Donington at 4020. Align with drawable ID, draw counts, shadow updates, light probe stage and the first visible frame of newly exposed cars. Compare the same segment without the turn. Separate a late CPU submission from queue delay and expensive passes before changing visual work. With 37–40% of intervals still above 16.68 ms, steady 60 FPS remains open.


#### Mac sky refresh and opponent placement

**Changes.** [G482](../log/G0482.md) keeps the G477/G478 update interval and source. On macOS Stage filters diffuse faces 0–3 into private storage. Publish finishes faces 4–5 from the same frozen mip chain, alongside the specular update, before copying the six faces. Each texel keeps all 1,024 samples in order. Whole updates and the other backends retain a six-face dispatch. The ignored Metal integration test (`cargo test --locked --release -p grid-app --test environment_map_switch -- --ignored --test-threads=1`) clears the public texture after a whole update, checks that Stage leaves it clear and compares all 49,152 bytes after Publish against the whole update. On every platform the opponent batcher reuses one placement decision per part across tracing, anchor voting and batch membership. Visibility, LOD choice and fade timing stay unchanged.

**What happens at the camera cut.** In local build `f2493c71a18c`, repeat with normal camera changes but without looking back. In the first twelve ticks from Istanbul 1860 the transparent interval was 7.52 ms with the turn and 7.53 ms without it. Simultaneous opponent fades averaged 7.11 and 0.67. At Donington 4020 the same comparison gave 5.15 and 4.30 ms, with 6.36 and 2.00 fades. A 175 ms Donington gap at 5141 included 146 ms from the preceding present GPU marker to the next CPU submission. The marker alone cannot identify the cause of the delay.

**Method.** Compare against `872e3e0c` in one local release (`9fa7e42a2433`). Use the G481 machine, settings and 5,400-tick protocol. Change view 15 times from tick 180 every 360 ticks. Look back 14 times from tick 360 for 60 ticks each. Use display timestamps from tick 500 through 5350, plus the union of windows from 7 ticks before to 62 after each camera event starting at tick 100. Join the first and last native Metal command buffers of the main submission to the drawable ID and probe step. These spans include waits and other GPU work in the same submission. A source change can cancel a staged update.

**Three runs per build per track.** The controls came from the initial interleaved experiments, followed by a separate series with just the two retained changes. Discard one Donington pair with focus loss and replace it. Report the high-load Istanbul pair separately below. Average per-run results except for counts and maxima. Car cost is cumulative `car_batch refresh_ms` per frame at the last full report, with tracing enabled. Probe p95 pools both steps within each run.

| Track | Car µs | Stage ms | Publish ms | Both steps mean ms | Probe p95 ms | Probe intervals >29 ms |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Istanbul | 150.81 → 140.82 | 17.17 → 15.81 | 14.37 → 14.62 | 15.77 → 15.21 | 20.17 → 18.84 | 55 → 32 of 293 |
| Donington | 153.77 → 147.25 | 17.45 → 15.83 | 14.35 → 15.38 | 15.90 → 15.61 | 23.93 → 21.04 | 46 → 46 of 268 |

| Track | Display FPS | Cockpit FPS | Process CPU ms/frame | GPU span ms | Display p99 ms | Camera gaps >33.34 ms | Worst camera ms | Acquisition to display p95 ms |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Istanbul | 58.16 → 58.32 | 55.90 → 56.09 | 34.91 → 34.62 | 13.77 → 13.79 | 25 → 25 | 2 → 6 | 37.50 → 37.50 | 41.31 → 41.31 |
| Donington | 58.55 → 58.49 | 56.47 → 56.57 | 36.61 → 36.73 | 12.91 → 12.80 | 25 → 25 | 2 → 1 | 37.50 → 37.50 | 41.04 → 41.07 |

All three runs on each circuit reduced car refresh time, Stage span and the two-step p95. Publish takes more of the work. Over all presented intervals the shares above 16.68 ms went from 36.48% to 39.83% on Istanbul and 37.95% to 37.81% on Donington. Gaps over 33.34 ms went from 4 to 9 and 3 to 2. Five of the six Istanbul camera gaps occurred outside both probe steps. Background load varied. In the later series a renamed executable was included in the external CPU sample, so use process CPU, not that sample, for comparison.

**Repeat on Istanbul.** Run candidate then control, followed by control then candidate. Repeat a pair that lost focus. With the control first in each comparison, car refresh went 146.92 → 142.53 and 150.00 → 143.25 µs, probe p95 went 20.21 → 19.36 and 21.58 → 19.90 ms. Camera gaps over 33.34 ms went 1 → 3 and 3 → 1. One candidate gap was 75 ms at tick 358, before the first rear-view command. The first CPU commit came 50.7 ms after the preceding present GPU marker, outside a sky update. The second control had higher background load. Treat these as local cost improvements only. Camera smoothness remains open.

**Screening.** Tighter swept-box tests cut shadow draws by about 20% on Istanbul and 26% on Donington. Holding off-screen LODs reduced fades after turns. Neither improved full-frame costs consistently, alone or with empty readback submission removal. Parallel diffuse reductions did not beat the original reliably. Grouping Metal passes across adjacent draws reduced submission work but increased GPU span on both circuits, including with separate timing boundaries. Returning compute trackers to the pool on Metal also failed to show a consistent win. In its extra Istanbul pair the control saw 2.96 other cores versus 1.19. The trial had 112.5 and 95.8 ms gaps at 5338–5339 with no probe update or camera change. Exclude these experiments from the patch.

**Images.** Repeat the G478 list independently of timing. All 62 pairs matched tick, car, camera and alpha. Median 8×8 luminance SSIM outside the top 400 and bottom two rows was 0.99254 on Istanbul and 0.99121 on Donington. Both minima occurred at tick 1620 (0.98083 and 0.97920). Inspect cockpit glass, opponents, the rear wing and shadows through the turn. The largest mean luma difference was 4.41/255 at Donington 1460. Two controls differed by 1.47 there. At 1485 the candidate differed from the controls by 0.31 and 0.44. The transient brightness variation remains unexplained. No missing geometry or persistent lighting change was evident in the inspected frames. In clean release `6fb1b52d6e3a` with `GRID_CAMERA_PRESSES=2,0.75`, both tracks completed 1,820 ticks with Temporal and all five race cameras.

**Next.** Trace the CPU lead at Istanbul 1548 and 1861 and time the individual transparent groups around 1860. A controlled repeat with identical exposure and a fixed camera path can separate lighting history from geometry. Neither local saving establishes sustained 60 FPS.


#### First-frame transparency and chase camera presentation (G483)

**Scope.** [G483](../log/G0483.md) keeps the previous phase's requests for stock geometry. It also checks the current cover material set for newly visible optics, decals and windscreens. On a turn or a look-back release, hundreds of transparent items can return together. A missing box forced a whole-view rectangle, blocking disjoint merges and the existing small-cover path for one frame. At Istanbul tick 1861 a screening control had 39 cover groups and 14.6 ms of transparent GPU work. Use the same padded world box and projection as the next frame. Visibility is a prefetch hint only. Missing geometry, missing visibility on a new item, disabled frustum culling and uncertain projections keep the conservative fallback. The camera fix keeps a moving car and an animated view on the same fractional tick (see [Change View](CAMERA_VIEWS.md)).

**Protocol.** Base `87b1a664`, instrumented arm64 release `8fe478d1f994`, same M4 on AC as G482, macOS 15.7.7, Rust 1.99.0, Bevy 0.19.1, wgpu 29.0.4. Muted fullscreen BMW 320si from 12th, autopilot, Enhanced, MetalFX Temporal, 1512×945 to 3024×1890, FIFO 2, automatic pacing. Each variant ran three times per track for 5,400 ticks. Rotate order between sets. Change view at 180 + 360k, look back for 60 ticks at 360 + 360k. All 18 logs show 15 changes and all 14 look-back cycles with no reported focus loss. A is the base, B adds current bounds and camera interpolation, C adds an overlapping encoder finish near the middle of the scaled replay. Same executable and tracing in all three. No capture during timing.

Mean of runs, with positive successive display timestamps for FPS and per-frame costs from stats windows at ticks 500–5350. CPU is process CPU-ms per frame including workers. Events count intervals over 33.34 ms across all three runs in the union of switch, reverse and return windows (−7 to +62 ticks, samples from tick 100). All runs had 25 ms display p99.

| Track | Variant | FPS | Cockpit FPS | CPU | GPU ms | Transparent ms | Submit ms | Acquire ms | Events | Worst event ms |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Istanbul | A | 58.29 | 55.94 | 35.03 | 13.73 | 3.80 | 3.87 | 3.58 | 7 | 104.17 |
| Istanbul | B | 58.01 | 56.11 | 35.09 | 13.51 | 3.53 | 3.90 | 2.35 | 2 | 216.66 |
| Istanbul | C | 58.12 | 55.88 | 35.58 | 13.55 | 3.65 | 3.48 | 2.81 | 7 | 104.17 |
| Donington | A | 58.42 | 56.37 | 37.09 | 12.66 | 2.93 | 4.14 | 2.11 | 2 | 37.50 |
| Donington | B | 58.58 | 55.90 | 36.96 | 12.75 | 3.01 | 4.15 | 2.60 | 2 | 41.67 |
| Donington | C | 58.36 | 56.09 | 37.76 | 12.67 | 2.97 | 3.75 | 1.78 | 1 | 37.50 |

**Return to forward view.** Pool matched display, command-buffer and GPU marker samples with positive transparency time in the first four ticks starting at 420 + 360k. Sum transparent markers over views. GPU span measures the start of the first through the end of the last native command buffer in the main submission. These sample counts are separate from the number of switches.

| Track | Variant | Frames | Cover groups | Transparent mean / p95 / max ms | GPU span ms | Display ms |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| Istanbul | A | 143 | 7.78 | 5.00 / 8.65 / 16.19 | 13.78 | 18.24 |
| Istanbul | B | 148 | 4.72 | 3.70 / 6.98 / 8.18 | 12.33 | 17.54 |
| Istanbul | C | 143 | 4.73 | 3.70 / 6.55 / 8.91 | 12.00 | 17.45 |
| Donington | A | 141 | 9.63 | 4.19 / 12.57 / 17.38 | 12.76 | 18.35 |
| Donington | B | 150 | 6.77 | 3.44 / 7.40 / 8.26 | 11.56 | 17.17 |
| Donington | C | 154 | 7.08 | 3.38 / 7.38 / 8.52 | 11.40 | 17.18 |

**Decision.** Keep B for the local reduction in return spikes. Whole-run FPS is effectively flat and the Donington GPU mean rose slightly. C shortens submit but uses more CPU on both tracks and has mixed tails. Leave it out along with alternate transfer rectangles, sinking disjoint covers past stock draws and an earlier encoder finish. In short Istanbul screening the early finish cut submit from 4.01 to 3.41 ms while acquire rose from 4.22 to 5.21 ms.

**Outlier.** The 216.66 ms Istanbul interval at tick 2761 in B1 came 61 ticks after a view press. The first commit was 197.7 ms after the preceding GPU completion, with 12.3 ms of GPU span. The other two B runs peaked at 20.83 ms within four ticks of that location. Keep the outlier. The trace cannot distinguish descheduling from application work before submission. Record a system trace on recurrence. Some intervals in A and C also exceeded 100 ms, including waits after GPU completion. Sustained 60 FPS remains open.

**Camera.** Across six moving close-to-far presses per track per variant (ticks near 1980 and 3780), measure the largest one-frame decrease in eye-to-car distance on the press. A → B was 48.1 → 4.2 cm on Istanbul and 98.8 → 0.2 cm on Donington. This measure includes real chase motion. The existing half-second blend still commits after 30–32 simulation ticks.

**Images.** Capture separately at ticks 90, 180, 181, 235, 360, 361, 420, 421, 422, 540, 601, 675, 780, 781, 900, 901, 925, 1120, 1140, 1141, 1260, 1270, 1300, 1390, 1485, 1500, 1501, 1505, 1548, 1580, 1620, 1645, 1680, 1740, 1800, 1801, 1860, 1861, 1862, 1865, 1980, 1981, 2000, 2011 with one tick per frame and interpolation off. All 88 A/B pairs matched tick, car, camera and alpha. At 3024×1890, G478 8×8 luminance SSIM (omit the top 400 and bottom two rows) had medians 0.99220 and 0.99173 and minima 0.97889 (Istanbul 1800) and 0.97155 (Donington 1620). B/C, which share bounds, had medians 0.99114 and 0.99017. Inspection of the A/B minima and returns at Istanbul 1861 and Donington 421 found no obvious clipped or missing parts. This finite check allows variation in lighting, smoke and history. Normal interpolation was assessed separately in the moving traces.


#### Transparent span planning, cockpit glass and Metal timing (G484)

[Log](../log/G0484.md) · Base `b3e9fbb2`. Same M4 on AC and G483 setup (macOS 15.7.7, Rust 1.99.0, Bevy 0.19.1, wgpu 29.0.4). BMW 320si, slot 12 of 12, muted fullscreen autopilot, Enhanced, Temporal 1512×945 → 3024×1890, FIFO latency 2, automatic pacing. Change camera at tick 180 and every 360 ticks thereafter. Look back at 360 + 360k for 60 ticks. Each of the 32 long runs in instrumented release `54a7fa63fdcb` recorded 15 changes and 14 reverse/return cycles over 5,400 ticks. One Istanbul control lost focus and was replaced. No recording during timing.

**Retained CPU change.** The renderer can only move a cover into an earlier compatible cover span. No destination exists before the first cover. Skip projecting leading stock batches, still project every cover candidate before the small-cover decision, and keep the intervening stock rectangles that block reordering. Retain the batch rectangle vector across draws. This changes neither the requested entities for next frame nor the retained order. The planning timer covers the batch walk, including projection and merging, after material validation and before publishing the next frame's requests. The instrumented control uses an empty vector per batch.

**Timing.** Means of per-run results at ticks 500–5350. FPS uses consecutive positive display intervals after removing zero timestamps. Plan columns are the mean of each run's median and p95 in µs. Cockpit samples exclude look-back. Event counts sum intervals over 33.34 ms in G483 windows from tick 100. All groups had 25 ms display p99. A is control, B is the planner only, C adds tighter pane transfers to B, D adds earlier wake-up to C, E also starts finishing the mirror encoder early.

| Track | Arm | Runs | FPS | Cockpit FPS | Plan median / p95 µs | GPU ms | Cockpit transparency ms | Event gaps | Worst event ms |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Istanbul | A | 3 | 58.19 | 55.83 | 43.23 / 101.18 | 13.73 | 5.26 | 4 | 37.50 |
| Istanbul | B | 3 | 58.37 | 56.19 | 29.47 / 82.69 | 13.59 | 5.23 | 6 | 41.67 |
| Istanbul | C | 3 | 58.34 | 56.52 | 29.51 / 81.85 | 13.61 | 5.31 | 2 | 37.50 |
| Istanbul | D | 2 | 58.37 | 56.59 | 30.60 / 83.88 | 13.80 | 5.25 | 0 | 33.33 |
| Istanbul | E | 3 | 58.17 | 56.24 | 30.23 / 86.03 | 13.65 | 4.94 | 0 | 33.33 |
| Donington | A | 3 | 58.59 | 54.81 | 55.36 / 108.85 | 12.73 | 3.69 | 1 | 37.50 |
| Donington | B | 3 | 58.19 | 55.46 | 41.00 / 92.78 | 12.91 | 3.65 | 4 | 37.50 |
| Donington | C | 3 | 58.06 | 54.37 | 42.05 / 87.22 | 12.83 | 3.54 | 6 | 37.50 |
| Donington | D | 2 | 57.93 | 55.95 | 41.32 / 89.64 | 12.95 | 3.66 | 2 | 37.50 |
| Donington | E | 3 | 58.40 | 56.50 | 41.31 / 88.40 | 12.58 | 3.41 | 12 | 112.50 |

Rotate A/C/E first, then compare B and D in both orders. These are separate runs and B/D were later in the session. An additional Donington B run (3.44 other cores, 56.68 FPS, median plan 40.46 µs) is outside the three repeats. Including it gives 57.81 FPS and 40.87 µs. Including the loaded D run (3.57 other cores) makes its two-run mean unsuitable for a precise FPS comparison. A separate final C/A pair on Donington gave 59.21 / 58.76 FPS and 42.29 / 54.17 µs median planning. The repeat kept the earlier outliers in the table. The robust finding is a smaller planning cost. End-to-end changes vary by track and session.

**Metal scheduling.** In short screens the absolute timer still overslept. A correction for late frames, a minimum of the three most recent waits, earlier mirror encoding and omitting the centre colour shader from sampled lens draws gave mixed results. D advanced sleep by one ninth of the request, capped at 880 µs, and accounted for elapsed sleep. Mean signed wake error fell to 0.01–0.02 ms from 0.67–0.76 ms in A. This did not consistently improve display intervals. E had more slow Donington camera events. Keep the existing pacing, mirror and centre passes.

**Donington stalls.** In C3, tick 1571 had a 692 ms interval with 681 ms in the post marker span. Tick 3406 had a 946 ms interval with only 12 ms of GPU span and 938 ms until presentation. The transparent markers were 4.0 and 4.2 ms. Neither was inside a camera window. These are elapsed intervals including possible stalls, not shader execution times. No comparable pause occurred in the additional C/A pair. E3 also had a 112.5 ms interval around a camera change, with 106 ms after GPU completion. The cause remains unresolved. Capture system scheduling and display events together on recurrence.

**Cockpit isolation.** The C prototype reused projected mesh triangles to restrict windscreen seed and resolve transfers after ordering. It reduced their geometric footprint by about 65% on Istanbul and 61% on Donington. This is pixel area, not measured bandwidth. In a separate release (`1db0e31ae537`) run one 5,400-tick race per track with the same cameras, gathering triangles in both arms. Alternate the final transfer rectangle in four-drawable blocks (original, tight, tight, original). Match positive transparent GPU markers for two visible pane groups in forward cockpit frames with no tick gap over three. The mean per-block transparent time was 5.374 → 5.392 ms across 189 Istanbul blocks and 3.562 → 3.476 ms across 188 Donington blocks. Requiring identical cover counts within each block gave +0.046 and −0.031 ms. Keep the simpler original transfers. The trials do not establish a consistent win from clipping panes.

**Images.** Use the 44 G483 ticks per track, one tick per frame, interpolation and FPS overlay off. Match tick, car and camera pose. For A/B all 88 pairs matched and median 8×8 luminance SSIM at 3024×1890 outside the top 400 and bottom two rows was 0.99055 and 0.99174. The minima were 0.96948 at Istanbul 360 and 0.97507 at Donington 2011. Both looked intact on inspection. For A/C use a repeat on Istanbul after the initial C run stopped reporting drawable presentations at tick 475 and saved black frames starting at 540, before entering the cockpit. The cause was not established. The repeat and Donington gave 44 matched pairs each, with median SSIM 0.99095 and 0.99175. Normal interpolation and switching were exercised in timing runs. These are finite checks.

**Decision.** Ship only B. The mean per-run planning median fell 32% on Istanbul and 26% on Donington. Around 128 and 135 leading stock items per plan respectively avoided projection across the logged replays. The savings are local. FPS was roughly flat and slow camera intervals increased in the B sample. Further work should trace scheduling across both the app and compositor before changing presentation deadlines. No camera, shader, resolution or quality settings changed.


#### Adjacent Metal render passes and compute trackers (G485)

**Protocol.** [G485](../log/G0485.md) follows [G484](../log/G0484.md) on the same Apple M4 on AC, macOS 15.7.7, Rust 1.99.0, Bevy 0.19.1, wgpu 29.0.4. Base `827ed549`. Muted fullscreen BMW 320si, autopilot from 12th of 12, Enhanced, Temporal 1512×945 → 3024×1890, FIFO 2, automatic pacing. Use the 5,400-tick G483 drive (change at 180 + 360k, reverse for 60 ticks at 360 + 360k). Each of the 18 long trials had 15 changes and 14 complete look-back cycles with no reported focus loss. No capture during timing. Rotate A/B/C on each track, reversing the sequence on the other track. Locked arm64 release `ebcb0f8e04c5`, same instrumentation throughout.

* A is the PR head before G485. B returns the intermediate compute trackers to the existing F1576 pool on Metal's empty pre-pass path. The original exit bypassed recycling. Sampled pool hits went from zero to over 99.98% in B and C. This counts reuse, not time saved. B alone did not reliably reduce CPU time.
* C combines B with sharing a native Metal command buffer across adjacent eligible render passes. Each pass still has its own encoder. No pass, draw, binding, attachment action, tracker update or timestamp is removed. Before appending, exclude pending and new discards, timestamp or occlusion descriptors, and commands outside a direct draw and state-setting allowlist. Other commands keep their boundaries. This relies on the Metal backend emitting no resource transitions. Recheck these conditions on wgpu upgrades.

Mean of three runs. FPS uses consecutive positive drawable presentation times, ticks 500–5350. CPU is process CPU-ms per frame including workers. Submit and acquire are elapsed ms. CB counts native buffers in the main submission. First→last is elapsed ms from the start of the first buffer to the end of the last buffer in submission order. Earlier buffers can still be active. See the G486 correction below. Trans is the sum of transparent GPU marker intervals across views. Do not equate moving a marker boundary with reducing GPU execution. Events count display intervals over 33.34 ms in the union of windows −7 to +62 ticks around changes, reversals and returns from tick 100. Display p99 was 25 ms throughout.

| Track | Arm | FPS | Cockpit FPS | CPU | Submit | Acquire | CB | First→last | Trans | Events | Worst event ms |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Istanbul | A | 58.03 | 55.91 | 35.08 | 3.84 | 3.32 | 92.6 | 12.39 | 3.72 | 1 | 37.50 |
| Istanbul | B | 57.96 | 54.87 | 35.54 | 3.88 | 3.56 | 92.5 | 12.40 | 3.80 | 2 | 37.50 |
| Istanbul | C | 58.35 | 56.79 | 33.13 | 3.51 | 2.07 | 66.2 | 12.74 | 2.96 | 0 | 33.33 |
| Donington | A | 58.55 | 56.31 | 36.97 | 4.21 | 1.96 | 88.3 | 11.47 | 2.89 | 1 | 37.50 |
| Donington | B | 57.84 | 55.29 | 37.43 | 4.12 | 3.16 | 88.0 | 11.98 | 3.27 | 3 | 37.50 |
| Donington | C | 58.41 | 56.30 | 35.72 | 3.80 | 2.63 | 66.5 | 12.48 | 2.56 | 2 | 58.33 |

**Outliers.** A separate process sampled its own 10 ms sleep, process usage and system VM counters on the Metal clock. The two G484 stalls over 600 ms did not recur. Four intervals reached 50 ms in this series. Istanbul B2 at ticks 702 and 4476 and Donington C3 at 4647 had first CPU commits 28, 54 and 32 ms after the preceding presentation buffer finished on GPU. At the view change at Donington C3 tick 2340 the GPU span was 12.9 ms and another 49.2 ms elapsed before display. No page-ins or swap traffic and no sample spacing above 15.1 ms in those windows. This does not identify a scheduler or compositor cause. Median external CPU load on Donington rose from 1.72 cores in A3 to 3.62 in C3 and 3.64 in B3. Keep these results.

**Images.** Repeat the G484 single-step captures with A and C, overlay off and interpolation off. All 44 pairs per circuit matched the camera, car pose and tick. Median 8×8 luminance SSIM outside the top 400 and bottom two rows was 0.99175 on Istanbul and 0.99033 on Donington. Reviewed the minima (0.97348 at tick 360 and 0.97210 at 1860) and the largest mean luminance offsets (1.85 levels at 540 and 0.47 at 1270). No visible loss in those samples. This does not cover every history or scene.

**Donington repeat.** Additional A/C/C/A series with release `4fb25cc5e5ce`, 5,400 ticks per run, same 43 camera events and no reported focus loss. Median external load averaged 1.77 / 1.67 cores in A / C. FPS went from 58.28 to 58.37 and forward cockpit from 55.95 to 56.51. CPU went from 37.45 to 35.59 ms, submit 4.18 to 3.84 ms, acquire 2.18 to 1.64 ms and the first-to-last interval 11.53 to 12.24 ms. There were 11 / 8 intervals over 33.34 ms from tick 500 and 2 / 4 in camera windows including early switches. C1 had all four, with a 120.83 ms gap at tick 1645 (25 ticks after leaving the cockpit). C2 had a camera maximum of 29.17 ms.

At tick 1645 the first CPU commit came 100.2 ms after the preceding presentation buffer finished on GPU. The main GPU span was 16.1 ms and the remaining display delay was 9.2 ms. The worst render frame in that window spent 75.6 of 114.0 ms in the mesh stage with zero mesh uploads. Across roughly 53 ms of the delay the process used less than 0.1 core. The sampler saw system page-ins and decompressions only after the commit and no game page-ins. This is consistent with blocking or preemption. It does not show that the mesh implementation, a specific process or VM pressure caused the stall. Next, sample thread wait states around the render schedule entry and mesh stage and correlate them with display timestamps.

**Screening.** In eight 2,120-tick screens, joining without B also reduced CPU on both tracks. Avoiding trailing stock projections and reusing the list of requested boxes gave no clear incremental win. Leave that out. In ten 2,220-tick screens on the second build, restricting joins to lamp passes alone, passes with colour and depth, or passes with at most 16 commands gave inconsistent results. Only about three joins per frame survived the lamp-only limit on Donington. About 13 came from Type2 stages in the unrestricted diagnostic. A 58 ms interval at Istanbul tick 1972 in the unrestricted screen included 47 ms after GPU completion. Keep all diagnostics local.

**Decision.** Use C on macOS Metal. The repeatable benefit is lower CPU and submit cost. The first-to-last interval grew, and the sum of view markers also grew (13.76 → 14.43 and 12.58 → 14.13 ms in the primary series). Transparent marker savings alone would overstate the improvement. Neither steady 60 FPS nor a reduction in rare camera hitches is established. Windows and Android keep the previous paths. Use `GRID_METAL_JOIN_RENDER=0` for B. Also set `GRID_WGPU_COMPUTE_TRACKER_POOL=0` to disable reuse globally for diagnosis. Run `cargo test --locked --release -p grid-app --test metal_passes -- --ignored --test-threads=1` both ways on a machine with a GPU. The tests read back alternating compute dependencies and attachment contents across clear, discard, load and copy boundaries.

#### Metal frame completion and irregular display intervals (G486)

**Correction to G485.** A buffer's queue index does not establish its completion order. The corrected G485 table labels the interval between two particular buffers as First→last. It cannot tell us when all GPU work finishes. Earlier first/last measurements have the same limitation. A new probe recorded the last ten buffers of a submission. In the controls the fourth buffer from the end labelled `upscaling` ended a median 4.59 / 4.46 ms *after* the final buffer on Istanbul / Donington and just 0.16 / 0.14 ms before the separate presentation buffer's GPU timestamp (1,676 / 1,634 matching frames). Type2 and UI work was still in flight. There is no evidence for a 4.7 ms idle period to recover.

Recompute the original long series using the interval between the first buffer starting and the presentation buffer ending, matching ticks 500–5350. This can overlap the next frame and includes waiting. Do not add it to CPU time or mistake it for busy time.

| Track | A → C elapsed ms | A → C acquire-to-display p95 ms | A → C intervals >29 ms | C on a sky refresh |
| --- | ---: | ---: | ---: | ---: |
| Istanbul | 17.84 → 17.46 | 41.33 → 41.21 | 67 → 44 | 29 of 44 |
| Donington | 17.00 → 17.25 | 40.70 → 40.97 | 72 → 64 | 47 of 64 |

**Separate cadence from workload.** In C, 69.9% / 63.8% of consecutive pairs of displayed intervals sum to 33.33 ± 0.05 ms. Correlation between consecutive intervals is −0.69 / −0.67. The drawable usually arrives just after the display of frame k−2 (median 0.46 / 0.44 ms). A long interval followed by a short one may feel uneven even if the pair fits the budget. The sky's Stage and Publish steps coincide with 76 of the 108 intervals over 29 ms but account for only 525 of 27,188 matched frames. Stage alone averaged 23.11 / 23.71 ms versus 17.06 / 17.04 outside either step. Replacing both steps with ordinary frames in this arithmetic model saves only about 0.08 ms per frame. A correlation is not a causal speedup.

**Independent GPU check.** Xcode Metal System Trace, eight seconds attached to the G485 clean release `d6269fefad60` on Istanbul starting at the tick 691 trigger. Same race and graphics, `GRID_CAMERA_PRESSES=2,0.75`. Filter exported `metal-gpu-intervals` to active grid-app entries by encoder name. Xcode warned about backdated signposts, so use GPU intervals only. This profile is excluded from FPS comparisons. Mean active intervals in ms include Temporal pre / mid / post 1.19 / 1.81 / 1.68 (488 / 487 / 487 samples), SSAO 1.73, atmosphere environment 1.15, atmosphere LUTs 0.82 and OSD fragments 0.73. The 8,279 Type2 fragment intervals total about 1.87 ms per MidProcessing occurrence. Work overlaps. These costs are not additive.

**Two alternative explanations tested.** In release `b64b63034321`, keep C and independently toggle (D) resolving the 3024×1890 HUD without storing its 4× MSAA scratch attachment and (E) using the existing Metal fence fallback with no shared event. Preserve completion handlers and command buffer tracking. One 2,340-tick run per variant per circuit with the G485 tick driver, ending the measurement at tick 2290. Reverse order on Donington. No reported focus loss.

| Track | C FPS | D FPS | E FPS | D+E FPS |
| --- | ---: | ---: | ---: | ---: |
| Istanbul | 58.48 | 58.21 | 57.07 | 57.46 |
| Donington | 57.15 | 57.27 | 57.16 | 57.78 |

The shared event did not explain the gap. D reduced the sum of view markers, but the first-buffer-to-presentation interval changed only from 18.12 to 18.04 ms and from 17.69 to 17.59 ms. A nominal 87 MiB attachment is not a measurement of external memory traffic. D+E had a 50 ms camera interval on Donington. Retain neither override. Resolve-only is worth isolating with hardware store counters before revisiting it.

**Next tests, in order.**

1. Measure the critical path at the last full-resolution passes. Tag individual Type2 stages and both upscalers. Check which outputs are actually consumed before eliminating any full-size round trip. Compare final GPU completion and display timestamps on the same drawable. Earlier direct UI and tiled Swig trials are negative controls.
2. Submit the ready, ordered prefix before recording transparency. Previous encoder splits only changed when encoding finished. Preserve pending writes, limit lead to one prefix and count the extra submit. Advancing the first commit by 2 ms can remove at most 0.35 / 0.44 ms of positive late-commit time per frame in the G485 C traces. Recheck the second submit and acquisition for displaced waits.
3. Test a bounded cadence correction driven by the last two confirmed presentation timestamps. Avoid delaying late frames. Reset on a missing callback, focus loss or display change. Judge interval variance and input latency independently from FPS. Redistributing the same pair does not raise throughput.
4. For sky outliers, test reusing deterministic diffuse sampling coordinates with unchanged sample count and accumulation order. Compare all six faces byte for byte. Budget the roughly 51 MiB lookup cost against saved arithmetic before retaining a table. Test slopes, changes of camera and cold starts. Keep the sky update schedule and the atomic publication of both maps.

#### Paired Metal presentation at half refresh (G487)

**Decision.** Stabilize the time between presentations for the existing Temporal 60 Hz pace on a 120 Hz Mac. In the two long comparisons per track the main gain was smoother delivery. FPS moved slightly and display p99 stayed at 25 ms. The GPU still regularly misses a 16.67 ms budget.

**Why two frames.** G486 found that an early frame often follows a late one. When submitting drawable k with FIFO latency 2, the most recent reliable presentation callback is usually k−2. Use the actual timestamps for k−2 and k−3. Start with two periods after k−2. Subtract 0.7 ms for display rounding and add 45% of the difference between one period and the observed interval, clamped to ±2 ms. Use Metal's timed presentation only for a future target less than 26 ms away. Never sleep or block on a callback. Revert to ordinary presentation on invalid, missing, stale or widely separated samples. Keep history per surface. Reset on configuration or leaving the eligible mode. Old callbacks retain only their previous history.

Only the focused primary window, a ready Temporal camera, FIFO or AutoVsync, latency 2 and the existing 120/2 pace are eligible. A different target, fallback to plain vsync, Spatial and other platforms keep ordinary presentation. This does not impose a new frame cap. For the developer control set `GRID_METAL_PAIRED_PRESENT=0`. The interval statistics include all valid frames including those where automatic pacing reverted to vsync.

**Long verification.** Base `5eb4cab3`, locked arm64 developer release `06653327ab1c`, Apple M4 on AC, macOS 15.7.7, Rust 1.99.0, Bevy 0.19.1, wgpu 29.0.4. Use the G485 muted fullscreen BMW 320si protocol, Enhanced Temporal 1512×945 → 3024×1890, 11 opponents, FIFO latency 2, automatic pacing. Two 5,400-tick drives per condition, order A/B/B/A on Istanbul and B/A/A/B on Donington. Each drive changes camera 15 times and looks back 14 times. No capture, reported focus loss or invalid engine GPU windows during timing. Tick and drawable probes were local to the measuring build. Settings and logs were isolated from the installed game.

Use consecutive increasing positive drawable timestamps at ticks 500–5350. Three control series had one gap in the sequence each. Do not bridge gaps. The table averages the two runs per cell. Near 60 counts intervals within 0.2 ms of 1000/60. SD is the population standard deviation of display intervals. Latency runs from drawable acquisition to display and excludes earlier input and simulation. CPU is summed process time across workers.

| Track | A → B FPS | Cockpit FPS | Near 60 | SD ms | ≥24.95 ms | Latency p50 / p95 ms | CPU ms/frame |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Istanbul Park | 58.02 → 58.29 | 55.55 → 56.32 | 39.99% → 70.15% | 4.37 → 3.43 | 12.54% → 9.97% | 33.01 / 41.34 → 32.99 / 40.72 | 33.63 → 33.79 |
| Donington | 58.36 → 58.60 | 56.58 → 57.00 | 32.31% → 81.19% | 4.29 → 2.82 | 9.41% → 7.27% | 32.15 / 40.65 → 32.95 / 37.27 | 35.56 → 36.53 |

**Trade-offs.** Near 60 rose in both pairs on both tracks. On Istanbul B1 timed presents were requested on roughly 55% of measured frames versus 79% in B2 as the game changed pace. Donington was around 84% in both. The 90th percentile of absolute changes between neighboring intervals remained 12.5 ms. Median acquire-to-display latency increased 0.80 ms on Donington, and CPU cost rose there by 0.97 worker-ms/frame. Intervals above 29 ms fell from 40/9007 to 12/9046 on Istanbul and 36/9059 to 16/9096 on Donington. Rare event counts are descriptive.

**Camera windows.** From tick 100 through 5350, take the union of −7 to +62 ticks around view changes, reversals and returns. Worst interval on Donington fell from 33.33 to 29.17 ms. Istanbul rose from 33.33 to 37.50 ms. The only candidate interval above 33.34 ms in these windows was at tick 3316, 16 ticks after returning from look-back. The first large submission was committed 20.13 ms after acquisition. GPU work through the presentation buffer ended 44.69 ms after acquisition, with display at 49.64 ms. This missed even the latest allowed pair target. The timestamps do not identify the source of the CPU delay. Neither seamless switching nor stable 60 FPS is established.

**Images.** Separate 1,910-tick runs with one step per frame, interpolation and FPS overlay off, HUD on. Match 90, 180, 181, 360, 420, 675, 900, 1140, 1260, 1270, 1300, 1500, 1620, 1645, 1801 and 1860 by pose and camera on each track. Median 8×8 luminance SSIM using the G485 crop was 0.98947 and 0.99055. Inspecting the minima (Istanbul 1140, Donington 1620) and largest mean brightness offsets (1645 on both) showed no obvious loss. Still images do not verify motion. The change leaves shading and render resolution untouched.

**Other trials.** Xcode Metal System Trace, separate seven-second Istanbul capture on `2c69c7cde52e`, trigger tick 680. Use active grid-app fragment intervals only. Ignore the backdated signpost warning for this GPU-only breakdown. Over 414 samples per pass, Type2 encode averaged 0.818 ms, motion 0.507, grade 0.269, low-resolution scene blit 0.112, UI 0.638 and final 1:1 blit 0.328. The empty 2D pass averaged 0.117 ms over 413 samples. Intervals can overlap.

- In 2,130-tick trials, advancing the queue submission through opaque draws before recording transparency moved first commit from 8.68 → 6.96 ms and 8.06 → 6.76 ms after acquisition. Time through the presentation buffer went 28.92 → 29.79 and 27.38 → 27.08 ms. An attempt to submit only already closed encoders had no eligible prefix without overlap. Repeating with overlap enabled confirmed an earlier commit on both circuits but no consistent speedup.
- Deferring the empty display clear, replacing a 1:1 texture sample with a load, and selecting diffuse cube faces without branches were inconclusive. In the 2,220-tick screens, combining all three with timing feedback versus feedback alone gave 57.03 vs 57.55 and 57.69 vs 57.23 FPS. Individual clear, load and overlap trials on Istanbul saw over four cores of other CPU activity, so avoid assigning their slowdown to the changes.
- A 14 ms minimum presentation duration gave 48% / 40% near 60. Screening feedback weights 0 / 0.20 / 0.45 gave 54 / 63 / 66% on Istanbul and 47 / 59 / 72% on Donington. These exploratory variants ran throughout the race. Only the gated policy was used in long verification.
- In the 2,400-tick screen, a 128×128 GPU table mapping binary16 values to RGB10 used the original equations but added three dependent reads. With feedback, display FPS went 57.11 → 56.81 and 57.28 → 57.13. No repeatable win. No table, shader, forced submission or diagnostic override from these trials ships.

**Next.** Trace CPU scheduling at the long intervals, including between acquisition and the first large commit. Test whether a ready prefix can be submitted without waiting for unfinished encoders. Profile the RGB10 conversion against its dependency on the MetalFX output before changing more arithmetic. Judge both missed deadlines and whole-frame cost.

#### Direct depth and pane backing on macOS (G488)

**Decision.** Remove redundant full-size transfers in the two-sample rail and scenery glass pass. The main depth is only read while seeding the private depth attachment. Bind its view directly when sampleable. For each glass lane, draw the same full-screen snapshot into the HDR transmission attachment and then read it in the next pass. Preserve the lane order, masks, resolve math, two samples, camera and Temporal settings. Keep COPY_DST for stock transmission. Select each fallback separately and rebuild scratch targets on extent or usage-path change. Other platforms keep the old copies.

At 1512×945 the direct path avoids allocating a Depth32 and an RGBA16F snapshot (16.35 MiB of logical pixels). A frame with two glass lanes skips three copies with 27.25 MiB of payload. A rail-only frame skips the depth copy. These numbers describe resource sizes, not measured DRAM traffic. The first active draw logged 3,014 rails and 108 panes at Istanbul, 1,200 rails and zero panes at Donington. Draw counts can change during a race.

**Method.** Base `93edbbbf`, locked arm64 release `c63c0b70590e` with temporary switches and the G487 driver. Apple M4 on AC, macOS 15.7.7, Xcode 26.3, Rust 1.99.0, Bevy 0.19.1, wgpu 29.0.4. Muted fullscreen Enhanced, Temporal 1512×945 → 3024×1890, latency 2, FIFO, paired pacing, F9, BMW 320si starting 12th of 12. For each 5,400-tick run cycle the camera at 180 + 360k, look back for 60 ticks at 360 + 360k. All 16 comparison runs completed 15 switches and 14 look-backs apiece. Same terminal drive record per circuit. No reported focus losses or missing drawable IDs in the measured spans.

Four pairs per circuit, two orders across the series. Istanbul control first in pairs 1 and 3. Donington control first in pairs 2 and 3. The second Istanbul series also ran each copy removal alone, outside the paired means. Ticks 500–5350. Average the per-run means or percentiles, sum event counts. FPS uses consecutive positive drawable presentation times. CPU is process time per displayed frame summed over threads. GPU span measures from the start of the first buffer of the large submission through completion of the presentation buffer. It includes stalls. Marker boundaries move when copies disappear, so a shorter transparency marker alone does not establish a faster frame.

| Metric | Istanbul copies → direct | Donington copies → direct |
| --- | ---: | ---: |
| Display FPS | 57.90 → 58.42 | 58.49 → 58.55 |
| Cockpit FPS excluding rear view | 55.85 → 57.15 | 56.49 → 56.72 |
| Process CPU ms/frame | 34.24 → 33.74 | 36.76 → 36.39 |
| GPU span ms | 17.83 → 17.15 | 17.14 → 17.09 |
| Acquire to presentation buffer completion ms | 28.13 → 26.69 | 27.13 → 26.99 |
| Acquire to display p95 ms | 41.16 → 39.50 | 38.97 → 38.74 |
| Display interval SD ms | 3.73 → 3.03 | 3.38 → 3.25 |
| Within 0.2 ms of 16.67 ms | 63.47% → 76.58% | 73.42% → 74.10% |
| Intervals over 29 ms | 88/17,976 → 65/18,138 | 51/18,160 → 44/18,177 |
| Display p99 ms | 25 → 25 | 25 → 25 |

The reduction in GPU span held in all four Istanbul pairs. In the two extra Istanbul runs per isolated change, direct pane backing averaged 17.26 ms, depth alone 17.71 ms, their matched controls 17.69 ms and both 17.15 ms. The pane path accounts for most of the Istanbul improvement. Donington CPU fell in all four pairs, but only three improved display FPS and the first pair lost 0.59 FPS. Treat its throughput as flat. The in-engine transparency marker went from 3.24 to 1.25 ms and 2.51 to 1.44 ms, while the full GPU marker sum went from 14.89 to 14.07 and 13.93 to 13.94 ms. Do not add these savings.

**Long frames.** Include ticks 100–5350 for the union of −7 through +62 ticks around view changes, look-backs and returns. Worst intervals were 41.67 → 37.50 ms (Istanbul) and 70.83 → 37.50 ms (Donington). Counts over 33.34 ms went 5 → 1 and 2 → 2. The longest direct interval anywhere was 50.00 ms at Donington tick 4593, outside those windows. Its first large commit took 23.76 ms from acquisition, including 7.29 ms finishing pending encoders. On Istanbul at tick 501 the same thread used only 0.40 ms of CPU during a 6.41 ms bind-to-graph gap. The timers cannot distinguish blocking from descheduling. The direct path still misses 60 Hz deadlines.

**Quality.** Separate 1,910-tick runs with the G487 list of 16 ticks, single step per frame, interpolation and F9 off, HUD on. All 32 camera and pose pairs matched. Median cropped luminance SSIM 0.99318 and 0.99166. No obvious degradation in the lowest-scoring pairs (360, 1620) or largest mean brightness shifts (420, 1645). This does not establish motion parity. The measured executable retained idle scratch allocations. The final implementation drops them when direct.

**Excluded trials.** Temporary release `3e18a00081e1`, 2,250 ticks per trial on each track. Finishing the scene encoder before MetalFX and starting the interior split early reduced median acquisition-to-commit across both tracks from 8.61 to 8.31 ms, yet FPS went 58.07 → 56.67 and 57.54 → 57.23. Starting remaining encoders at view end or using float bucket arithmetic for RGB10 gave no consistent gain, including all four together. Xcode Metal System Trace, separate seven-second Istanbul capture starting around tick 680. Match active Type2 encode fragments to the nearest Temporal postprocessing end within 5 ms. For 420 of 421 encode samples with a matching end the encode began effectively at that boundary, with zero observed overlap and an average 0.796 ms of active fragment time. This does not isolate the cost of the conversion instructions.

On `c63c0b70590e` the 2,300-tick interactive thread priority trial raised process CPU on both circuits without improving display throughput. Raising priority together with both direct paths and clearing the private seed attachments also failed to beat the direct paths consistently. A first Istanbul trial with both paths and seed clears had a 79.17 ms interval at tick 438. It did not recur in the four long direct runs. No forced priority, extra seed clears, shader changes, timing probes or test driver ship.

**Next.** Capture thread states and waits around the long bind and submit gaps using a scheduler trace. Correlate them with command buffer completion and presentation on the same clock. For GPU work, measure rail seed bandwidth and SSAO separately with the direct paths active. Require paired camera-window and full-frame gains before changing sample coverage or pass ordering.

#### Skip fully replaced rail lighting on macOS (G489)

**Kept.** In the two-sample rail variant of `foundation_backing.wgsl`, skip standard PBR and its post-lighting call when UV A is present, the material is lit and the authored lighting weight is exactly 1. The later mix fully replaces that RGB and the shader restores raw alpha for coverage. Preserve decals, authored shadowing, specular, haze, both samples and all geometry. Unlit materials, missing UVs, partial weights (including timeline transitions), other passes and other platforms keep ordinary lighting. Use `GRID_METAL_RAIL_LIGHTING=0` in a developer build for the control. This is a GPU saving with mixed presentation results.

**Protocol.** Base `3fec404a`, M4 on AC, macOS 15.7.7, Xcode 26.3, Rust 1.99.0, Bevy 0.19.1, wgpu 29.0.4. Same G488 muted fullscreen 120 Hz FIFO auto pace, latency 2, Enhanced Temporal 1512×945 → 3024×1890, F9, BMW 320si starting 12th of 12. Six 5,400-tick pairs per track, three in each order. Change at 180 + 360k, look back for 60 ticks at 360 + 360k. All 24 runs completed 15 switches and 14 look-backs each. Terminal drive record matched per circuit. No reported unfocused frames, missing drawable IDs or missing large submissions in the main comparison.

Two pairs per track with each locked release. `0d88edebfad6` included phase, thread CPU and submit probes. `0c5bb33a9f36` and `5d16aa3617c4` kept drawable and command buffer callbacks, without the per-stage probes or per-frame pose trace. The last also logged the pacing decision once per second. Use the same executable for both arms of each pair. Drain output through a pipe for all long pairs. No trial scheduling policy in this comparison. As in G488, use ticks 500–5350 and average run means. Pool intervals for tail percentiles and counts. GPU span runs from the first buffer of the large submission through completion of the presentation buffer, including stalls.

| Metric | Istanbul Park off → on | Donington off → on |
| --- | ---: | ---: |
| Display FPS | 58.47 → 58.68 | 58.33 → 58.48 |
| Forward cockpit FPS | 56.91 → 57.23 | 56.49 → 56.84 |
| GPU span ms | 17.25 → 16.89 | 17.13 → 16.89 |
| GPU span p95 ms | 19.59 → 19.21 | 19.50 → 19.34 |
| Acquire to presentation buffer completion ms | 26.75 → 26.25 | 26.82 → 26.41 |
| Process CPU ms/frame | 32.94 → 33.17 | 35.96 → 36.18 |
| Within 0.2 ms of 16.67 ms | 66.35% → 64.49% | 74.90% → 78.46% |
| Display p99 ms | 29.17 → 29.17 | 25 → 25 |
| Display intervals over 29 ms | 280/27,232 → 316/27,334 | 93/27,162 → 126/27,227 |
| Display intervals over 33.34 ms | 25 → 26 | 4 → 5 |

GPU span fell in 11 of 12 pairs, including all six Donington pairs. Mean GPU savings were smaller with the lighter probes (17.20 → 16.94 and 17.15 → 16.94 ms). FPS differences are small. CPU cost rose slightly and some tails worsened. Stable 60 FPS and smoother camera changes are still open.

**Camera windows.** Ticks 100–5350, union of −7 to +62 ticks around switches, rear views and returns. Intervals above 33.34 ms went from 15 to 21 on Istanbul and stayed at three on Donington. Maxima went 70.83 → 91.67 and 41.67 → 41.67 ms. The 91.67 ms display interval at tick 1099 included a 67.18 ms delay from acquisition to first large commit, with 47.56 ms in pending encoder finish. In a lighter run, a separate 83.33 ms interval at tick 2693 showed 59.20 ms to first commit and 15.74 ms GPU span. These pre-commit stalls did not consistently occur at the same camera transition. Do not attribute them to a particular lock from these timings.

**Images.** Separate 1,910-tick runs on `5d16aa3617c4`, same 16 ticks, pose matching, one step per frame and luminance crop as G487. Interpolation and F9 off, HUD on. All 32 pairs matched poses. Median SSIM 0.99135 and 0.99108. The lowest scores (both at 1620) and largest mean brightness shifts (1645 and 1140) showed no obvious loss of rail, track or car detail in the inspected frames. Still images do not establish parity in motion.

**Profiling and rejected trials.**

- Xcode System Trace on Istanbul, requested seven seconds, 3.865 s of exported thread states. Align the render thread's phase markers with running intervals by cross-correlation. Across 219 view recordings the mean 2.246 ms included 2.190 ms running, 0.013 ms blocked and 0.015 ms preempted. In the slowest recording, drawable 1174 near tick 1255, the thread was blocked 2.508 ms and woken by the stdout thread. Synchronous phase writes shared the log destination. This may be instrumentation overhead. The sample does not explain the separate stalls above.
- Seven-second Metal System Trace captures starting around tick 680, control and the combined shader trial. Use active GPU intervals only. Ignore the signpost backdating warning for this breakdown. The combined seed and rail fragment interval averaged 0.804 → 0.496 ms (417 and 434 intervals). SSAO went 1.720 → 1.709, Type2 RGB10 encode 0.780 → 0.802. Capture windows differ and intervals can overlap. Only the rail change also showed repeatable independent whole-frame GPU savings.
- Screened 2,290 ticks per circuit for the standard-lighting bypass, zero-alpha discard, SSAO sector masks and sparse inverse projection, exact 2× alpha indexing for RGB10, finishing the encoder preceding a ready buffer on the calling thread, and combinations. No reliable incremental gain from the other changes. In 2,600-tick screens, excluding ready buffers from finish tasks and dispatching SSAO at 16×8 or 8×4 instead of 8×8 also gave mixed results. Keep 18 samples, original workgroup size, RGB10 quantization and executor.
- After an overrun the 120 Hz pacer can leave 60 Hz for at least 20 seconds. Tried holding 60 when the entry rule still fits, extending that decision to four seconds, and shortening retries to four seconds. Compared against rail-only at 3,990 ticks, then tested hold plus retry in reverse-order 5,400-tick pairs. Some changes never triggered. Exclude both affected Donington pairs after focus loss in three runs. All four repeats stayed focused, but other CPU activity varied from 3.42 to 5.20 core equivalents. No reliable incremental benefit. Leave cadence policy unchanged.

**Next.** Capture a naturally slow pre-commit interval with low-overhead per-encoder timestamps in memory. Separate the last worker to start from the last worker to finish and correlate each with thread states. Test pacing against the same recorded workloads before more live comparisons. Monitor the fraction of camera-window intervals above 33.34 ms independently of mean GPU time.

#### Overlap packed Temporal prepass encoding on Apple Silicon (G490)

**Change.** At the main 3D pass boundary, start finishing the preceding encoder on Bevy's existing compute pool while the render thread records the main draws. Retain the encoder's slot and wait for every result at the usual join. The queue receives the same draws in the same order, in one submission. Keep the extra cockpit split before transparency. This changes neither MetalFX history nor camera interpolation, sample coverage, resolution or draw selection.

The new default applies to the primary Type2 view on Apple Silicon with supported packed Temporal, shared view encoding, parallel finish and more than one compute worker. Recheck the scaler on each frame. Keep Spatial, float-only Temporal, secondary views, lamp replay and other platforms on their existing defaults. In a developer build use `GRID_VIEW_OVERLAP=0` for the previous path. Explicit `1` still opts into the broader overlap experiment, including lamp backing when present.

**Question.** G489 saw a 47.56 ms encoder join. Was the render thread waiting for workers to start? Record monotonic timestamps, thread IDs and per-thread CPU in memory at extraction, render stages, task start and completion, join and first large Metal commit. Record presentation and GPU times with Metal callbacks. Write the records after the drive. Use thread CPU differences only within a single thread, since awaiting a task can resume on another worker. Compute presentation intervals on the drawable clock. Align acquisition to that clock with the measured clock offset.

In the initial G489 control, the last finishing task started 0.075 / 0.071 ms after entering the join on average (Istanbul / Donington). The gap after its completion averaged 0.016 / 0.017 ms. Its work took 2.85 / 3.10 ms. At Donington tick 1208 it started after 0.03 ms and took 12.22 ms including 4.66 ms of thread CPU. That leaves time off CPU, with no evidence to distinguish blocking from preemption. The common cost was finishing one long encoder. Moving part of that work before the join shortens the critical path. The earlier 91.67 ms display interval did not recur in the controls, so its root cause remains open.

**Comparison.** Base `7013a607`, local instrumented release `81a6258edb6c`, M4 on AC, macOS 15.7.7, Rust 1.99.0, Bevy 0.19.1, wgpu 29.0.4. G489 race setup, fullscreen Enhanced, Temporal before Type2, 1512×945 → 3024×1890, FIFO latency 2, automatic 120 Hz pacing, F9, muted BMW 320si on autopilot in slot 12 of 12. Change view at tick 180 + 360k and look back for 60 ticks at 360 + 360k. Three 5,400-tick pairs per track. A uses G489, O enables overlap on the same binary. A/O, A/O, O/A on both tracks, with separate screening runs interleaved. The primary view used scene colour without lamp backing, so the additional lamp splits were inactive. All 12 runs matched the final pose and velocity per circuit, completed 15 switches and 14 rear views before the final tick, and had no reported focus loss, missing drawable IDs or invalid GPU intervals in the comparison. Estimated external load ranged from 1.58 to 2.50 cores on Istanbul and 1.55 to 1.61 on Donington.

Average run means over ticks 500–5350. Process CPU uses one-second stats windows. GPU span includes stalls through completion of the presentation buffer. Camera rows pool the union of −7 through +62 ticks around switches, rear views and returns, ticks 100–5350. Acquisition wait precedes the measured acquisition-to-commit interval.

| Metric | Istanbul A → O | Donington A → O |
| --- | ---: | ---: |
| Display FPS | 58.81 → 59.25 | 58.98 → 59.23 |
| Acquire to first large commit ms | 7.78 → 6.54 | 8.18 → 6.66 |
| Pending encoder join ms | 3.01 → 1.52 | 3.36 → 1.58 |
| Acquisition wait ms | 1.50 → 1.31 | 1.98 → 2.72 |
| Acquire to display ms | 32.98 → 32.09 | 33.06 → 32.32 |
| Process CPU ms/frame | 33.29 → 34.01 | 35.78 → 36.06 |
| GPU span ms | 16.68 → 16.66 | 16.62 → 16.93 |
| Camera pre-commit p99 ms | 11.90 → 10.16 | 11.89 → 9.94 |
| Camera join p99 ms | 4.97 → 3.00 | 5.31 → 2.97 |
| Camera joins over 5 ms | 70 → 1 | 251 → 0 |
| Camera display p99 ms | 25 → 25 | 25 → 25 |
| Camera display max ms | 41.67 → 33.33 | 41.67 → 33.33 |
| Camera intervals over 29 ms | 37/8,084 → 7/8,143 | 25/8,123 → 31/8,167 |
| Camera intervals over 33.34 ms | 2 → 0 | 3 → 0 |

**Limits.** Pre-commit and acquisition-to-display time improved in all six pairs. Total CPU increased, and part of the saving moved to acquisition on Donington. All five camera intervals over 33.34 ms in A came from two runs. Two were near view changes on Istanbul and three after returning from rear view on Donington. The comparison does not establish a zero hitch rate. Outside those windows O had a 50 ms interval at Istanbul tick 2825. The first render stage took 15.0 ms, acquisition 0.1 ms, acquisition to commit 16.02 ms and GPU span 18.01 ms. Continue tracing scheduling in the mesh and resource preparation stages and presentation under background load. Sustained 60 FPS remains open.

**Excluded.** One 5,400-tick run per track each with a separate three-worker encoder pool, the render thread no longer helping the global executor, or two or three shared workers alone. No consistent latency gain. Combining overlap and two shared workers over three runs per track reduced process CPU to 31.06 / 33.90 ms, but left two / four camera intervals above 33.34 ms. The latter four were in a run with about 3.56 cores of background work. The combination also had a 112.5 ms interval elsewhere on Istanbul. Keep the ordinary pool size.

**Images.** Run each arm separately to tick 1800 on each circuit with F9 off, interpolation off and one tick per frame. Capture ticks 178, 200, 366, 423, 548, 720, 784, 922, 1092, 1145, 1260, 1282, 1443, 1510, 1620 and 1645. All 32 pairs matched tick, interpolation, view and logged camera and vehicle poses. Median 8×8 luminance SSIM outside the top 400 and bottom two rows was 0.99136 / 0.99162. Compared the lowest scores (720 / 1620) and highest mean luminance offsets (548 / 1443) visually. No apparent missing geometry or loss of image detail in those samples. This does not establish parity throughout motion.

#### Direct mesh page uploads on Apple silicon (G491)

**Scope.** Bevy keeps two CPU mirrors for mesh inputs and local culling bounds. Moving a car changes its transform but rarely its local box. G491 leaves bit-identical bounds clean on the existing-instance fast path, checks every component including signed zeros and still updates motion history. New instances, changed layers and changes of culling mode keep the normal initialization path.

On arm64 macOS, send consecutive dirty pages directly to their original offsets. Merge across at most one clean page and use one full write on allocation, reallocation or a ninth disjoint run. Keep the CPU mirror authoritative. The two 256-element page types contain 24 KiB of input data and 8 KiB of bounds. No new command buffer or compute dispatch is required. Other targets keep Bevy's normal choice between full writes and GPU scatter. On all targets, growth and truncation now retain a dirty bit for a partial last page, including a one-element page at the start of a new 64-page word. No change to shading, geometry detail, resolution, camera interpolation or MetalFX history.

**Screens.** Base 81bfc971. Forty separate 1,820-tick drives across both tracks, excluded from the long comparison. Use the same binary for the control and each variant in a round. Run variants in reverse order on Donington.

- Release `7c5bfd5d715d`. CPU-culling result batching, inline direct phase buffer writes, an extra 0.6 ms of allowance in the paired display deadline, batching with inline writes, then all three. The mesh collector actually used the GPU culling branch even with direct draws on the primary camera. The Donington control spent its measurement window at plain vsync. No reliable gain from these combinations.
- Release `bd8a34dcf57a`. Skip identical bounds, skip history writes for identical transforms, prefer full writes up to 2 MiB, then bounds with history alone and combined with full writes or a two- or five-wait pacing threshold. Sample the existing GPU culling fast path every 300 frames after frame 300. Only 4 of 3,505 / 3 of 3,139 sampled boxes differed in the controls (Istanbul / Donington). Skipping identical bounds alone lowered bounds traffic to 66 / 78 KiB per frame but normally invoked the scatter pass. GPU span increased from 17.08 to 18.47 / 16.84 to 17.61 ms. A 104.17 ms display gap at Istanbul tick 759 with the full-write experiment had a 0.04 ms acquisition wait and 82.86 ms from acquisition to first large commit. Its cause is unresolved.
- Release `3df93169f3e7`. Try direct ranges for bounds with the equality check, for input alone, for both with the check, then combine the latter with history elision or inlining. The joint change cut preparation from 1.24 to 1.03 / 1.25 to 0.98 ms. Neither extra change consistently improved the camera tail.

**Long comparison.** M4, macOS 15.7.7, Rust 1.99.0, Bevy 0.19.1, wgpu 29.0.4. Same `3df93169f3e7` instrumented release for both arms. Muted fullscreen BMW 320si on autopilot, 11 opponents, Enhanced, Temporal 1512×945 → 3024×1890, F9, 120 Hz FIFO latency 2 and automatic pacing. Change camera at 180 + 360k ticks and look back for 60 ticks at 360 + 360k. All 14 drives reached tick 5,400 with 15 changes, all five views, 14 rear views before the final tick, identical terminal pose and velocity per circuit and no reported focus loss. No missing drawable IDs or large commits in the comparison. A is G490. B uses both direct uploads and unchanged bounds suppression. Istanbul A/B, B/A, A/B. Donington B/A, A/B, B/A plus a fourth A/B pair after the camera tail worsened.

Average run means over ticks 500–5350. Display FPS uses successive Metal presentation timestamps. Process CPU is a frame-weighted estimate from one-second windows, summed across threads. GPU span includes stalls. Upload volume counts just these two destinations. Preparation spans phase sort completion to the bind group stage. Pool camera intervals within −7 through +62 ticks of view changes, rear views and returns, ticks 100–5350.

| Metric | Istanbul A → B | Donington A → B |
| --- | ---: | ---: |
| Display FPS | 59.18 → 59.25 | 58.94 → 59.06 |
| Mesh inputs and bounds KiB/frame | 3,254 → 949 | 3,932 → 1,307 |
| Mesh stage ms | 1.46 → 1.44 | 1.51 → 1.49 |
| Resource preparation ms | 1.27 → 0.99 | 1.32 → 1.03 |
| Process CPU ms/frame | 33.61 → 33.18 | 36.49 → 35.82 |
| GPU span ms | 16.89 → 16.75 | 16.95 → 16.78 |
| Wait for drawable ms | 1.42 → 1.23 | 1.64 → 1.70 |
| Render start to large commit excluding acquisition ms | 7.92 → 7.65 | 8.22 → 7.85 |
| Acquire to display ms | 32.26 → 31.98 | 32.51 → 32.23 |
| Camera preparation p99 ms | 2.07 → 1.69 | 2.20 → 1.79 |
| Camera display p99 ms | 25 → 25 | 25 → 25 |
| Camera display p99.9 ms | 25 → 25 | 25 → 29.17 |
| Camera intervals over 29 ms | 8/8,133 → 4/8,153 | 7/10,844 → 17/10,861 |
| Camera intervals over 33.34 ms | 0 → 1 | 1 → 1 |
| Camera maximum ms | 29.17 → 41.67 | 37.50 → 50.00 |

**Limits.** Resource preparation improved in all seven pairs. The small FPS differences do not establish sustained 60 FPS. The second Donington B run had 14 one-second samples at plain vsync. Excluding that entire pair changes the mean wait from 1.66 to 1.50 ms but still leaves 2 versus 14 camera intervals above 29 ms. The 50 ms interval at tick 2722 had 13.78 ms between extraction start and render start, 10.51 ms in the mesh stage, 0.09 ms acquisition wait and 0.59 ms resource preparation. The 41.67 ms interval on Istanbul at tick 4357 had 31.21 ms GPU span. These observations do not locate the cause of the stalls.

**Images.** Separate 1,910-tick runs. Use G487's 16 capture ticks, one simulation step per frame, interpolation and F9 off. Match tick, view, player and camera position and orientation in all 32 pairs. Median 8×8 luminance SSIM on rows 400–1887 was 0.99148 / 0.99314. Both minima occurred at tick 1620 (0.97157 / 0.96510). No obvious missing track or vehicle detail in those pairs. This does not establish parity in motion.

**Extra timing check.** After the comparison, keep the same uploads and change only the paired deadline allowance from 0.7 to 1.3 ms. One 5,400-tick pair on Istanbul and two in opposite orders on Donington. All six completed without reported focus loss. Istanbul wait was 1.25 → 1.27 ms. Donington wait was 1.48 → 3.38 and 1.69 → 3.14 ms. Both modified Donington runs dropped to plain vsync for part of the window. Reject the timer change. At Donington tick 1293 one 125 ms presentation interval included 47.76 ms preparing resources and 42.76 ms in the bind stage, with a process load of only 0.45 cores and 0.08 ms waiting for a drawable. The trial does not prove that the deadline change caused that gap. Next, correlate worker scheduling and queue writes with the prepare and bind stages around cockpit entry. Keep the unmodified timing policy as the control.

**Verification.** The new [range tests](../crates/grid-app/tests/metal_upload_ranges.rs) exercise 65,536 dirty masks, fragmentation, growth across a 64-page word and partial final pages. The Apple silicon readback test compares every tag after changes, an idle frame, reallocation, truncation and regrowth. The release measurements used local instrumentation. The final patch also corrects partial dirty-word tracking and removes all measurement hooks.

#### Cockpit allocations and Metal catch-up intervals (G492)

**Two different delays.** In G491 the Donington tail got worse despite faster uploads. Repeated G491 controls here also show long intervals, with a different mix of automatic pacing and plain vsync. Compare within this series. We did not reproduce the exact 50 ms G491 stall or establish that the upload patch caused it.

- **Entering the cockpit.** Enabling the mirror creates many small buffers. In the first Donington screening frame, 62 of 180 resource creations were four-byte offset tables. The bin unpacking shader reads this mapping without writing it. On Apple silicon Macs reuse one immutable storage buffer when the complete CPU table is exactly `[0]`. Keep per-batch instance data and use private offsets for growth, holes, permutations and `GRID_WBIB_ALWAYS_UPLOAD=1`. The table belongs to Bevy's GPU resource lifetime. Removing a bin can leave holes even in a batch with one live bin.
- **Uneven display.** The paired clock runs only when Temporal is using the existing 60 Hz target on a 120 Hz display. For drawable k the previous feedback interval ends at k−2. When that interval was one refresh and k−1 took two, the old +2 ms correction minus 0.7 ms allowance requested k about 17.97 ms after k−1. This missed the 16.67 ms boundary. A recurring Donington sequence was 33.33, 8.33, 8.33, 16.67 ms, sometimes with only 14–16 ms GPU time and over 20 ms between GPU completion and display. For a positive interval up to 9 ms, keep the ordinary two-period target and allowance without the positive correction. Keep the missing, late and stale callback fallbacks. No extra queued frames or change to the frame cap.
- **Worker scheduling.** At the nine baseline cockpit entries per circuit, the mean time from entering the mesh scope to the last worker starting was 0.127 / 0.110 ms (Donington / Istanbul). Mesh collection took 0.289 / 0.255 ms wall time and 0.742 / 0.607 ms summed worker CPU. The batched instance write scope took 0.283 / 0.256 ms. Per-entry maximum worker wall time minus same-thread CPU in the upload tasks averaged 0.013 / 0.021 ms. These measurements do not support increasing worker priority for normal entries. They do not measure every scheduler wait.

**Screening.** Use temporary release probes to record thread CPU, monotonic time, task starts and ends, device creations through RenderDevice, large commits and Metal drawable IDs, requests and presentation callbacks. Count buffer, initialized buffer and texture creation calls, not driver allocations. Short Donington runs were 1,820 ticks. Inline small writes with a parallel current buffer, inline all writes, raising render thread QoS, retaining mirror pipeline IDs with dirty-entity invalidation, initializing new bin storage directly, and combinations did not reliably remove the spike. The initial thread hook only affected render threads. After checking thread IDs and QoS, the explicit compute pool test raised four workers as well. Its combination with mirror caching and shared offsets had 60 camera intervals above 29 ms in one short drive. Keep the normal scheduler. Retaining mirror IDs alone reduced specialization work items from 253 to 154 on the first entry but saved about 0.07 ms. Direct initialization did not reduce creation counts. In separate long runs sharing offsets alone still produced the short/normal/long sequence. Skipping the deadline entirely after a short interval also interrupted it on Donington. Prefer retaining the ordinary deadline.

**Confirmation.** Base `d0e53f5c`, one instrumented release `e18e5333ba92`, Apple M4 on AC, macOS 15.7.7, Rust 1.99.0, Bevy 0.19.1, wgpu 29.0.4. G491 setup, muted fullscreen Enhanced, Temporal 1512×945 → 3024×1890, F9, FIFO latency 2, automatic pacing, BMW 320si under autopilot in slot 12 of 12. A is G491, B combines the shared offset and the catch-up rule. Donington A/B, B/A, A/B. Istanbul B/A, A/B, B/A. All 12 drives reached tick 5,400, matched terminal pose and velocity per track, changed view 15 times at 180 + 360k ticks and looked back 14 times at 360 + 360k for 60 ticks before the end. No reported focus losses, missing samples in the comparison or invalid GPU intervals. Two separate offset-only trials at 3024×1844 were excluded and the comparison repeated at 3024×1890.

Average run means over ticks 500–5350. Display intervals use consecutive actual presentation timestamps. Pool camera intervals at ticks 100–5350 from −7 through +62 ticks around switches, rear views and returns. Entry rows use the first rendered frame at or after each logged head-cam switch, nine per arm per circuit. Preparation spans Prepare to Bind. Submission time starts at render start and excludes drawable acquisition. GPU span includes stalls.

| Metric | Donington A → B | Istanbul Park A → B |
| --- | ---: | ---: |
| Display FPS | 59.54 → 59.60 | 59.82 → 59.78 |
| Drawable wait ms | 6.85 → 6.86 | 6.74 → 6.61 |
| CPU to large commit ms | 7.17 → 7.15 | 7.08 → 7.06 |
| GPU span ms | 16.93 → 16.95 | 17.14 → 17.01 |
| Acquire to display ms | 34.03 → 33.93 | 34.10 → 34.01 |
| Entry resource creations | 166.3 → 117.6 | 215.1 → 141.3 |
| Entry preparation ms | 2.17 → 1.67 | 2.64 → 1.90 |
| Entry mesh stage ms | 4.75 → 5.15 | 4.77 → 4.56 |
| Entry CPU to large commit ms | 14.06 → 14.25 | 13.66 → 12.75 |
| Entry display interval ms | 20.37 → 19.44 | 18.52 → 21.30 |
| Camera preparation p99 ms | 1.52 → 1.49 | 1.67 → 1.61 |
| Camera display p99 ms | 25 → 25 | 25 → 25 |
| Camera intervals above 29 ms | 69/8,170 → 9/8,163 | 38/8,226 → 11/8,209 |
| Of those, preceded by ≤9 ms then 16–17 ms | 61 → 0 | 20 → 0 |
| Camera intervals above 33.34 ms | 0 → 0 | 1 → 0 |
| Worst camera interval ms | 33.33 → 33.33 | 120.83 → 33.33 |

**Limits.** Entry preparation and counts above 29 ms improved in all six pairs. Donington counts were 21/15/33 → 3/1/5 and Istanbul 10/16/12 → 5/1/5. Mean FPS was essentially unchanged. The narrower preparation improvement did not consistently shorten the entire entry frame. Two additional issues remain:

1. On Istanbul A3 at tick 1164 the 120.83 ms interval included 91.38 ms in the mesh stage. Its collecting thread spent about 0.4 ms of CPU during a 33.38 ms scope. On B2 outside camera windows at tick 702, a 120.83 ms interval included 96.89 ms from extraction start to render start. Tick 708 took 50 ms. The candidate did not eliminate these rare pauses. Record OS thread states around extraction and the render hand-off to distinguish blocking from preemption.
2. On Donington, profile the remaining mesh stage during the cut. In one candidate capture a 29.17 ms interval had a 31.03 ms GPU span. The new rule only addresses repeated presentation feedback. Stable 60 FPS remains open.

**Images.** Separate 1,910-tick runs at the 16 G487 ticks per track, one tick per frame, interpolation and F9 off. Matched tick, alpha, view and car and eye poses in 32 pairs. Median 8×8 luminance SSIM over rows 400–1887 was 0.98846 / 0.99070. Compared entry frames and the lowest-scoring pairs (tick 1620 on both). No obvious missing mirror content, track geometry or car details. These samples do not establish parity throughout motion.

#### Reduce extraction stalls on Apple silicon (G493)

**Change.** During a race Bevy temporarily gives the render world the simulation world. Both wait for extraction. Run the short ExtractSchedule systems on the caller on Apple silicon Macs. Keep parallel queries, the Render schedule, graph and worker priorities unchanged. Replacing the executor resets its final flush policy. Restore the extractor's deferred flush so commands still run after returning the simulation world. A two-frame test checks this boundary. In a developer build set `GRID_EXTRACT_SERIAL=0` for the previous path. Disabling frame or fixed serialization or setting an explicit perf_test also bypasses this policy.

**System traces.** On Istanbul attach Xcode Instruments System Trace to the running game with `xcrun xctrace record --template "System Trace" --attach <pid>`. Export the thread-state table. Align its start with sampled wall time and uptime, then join local extraction, render and Metal timestamps by frame and drawable. Keep captures local. The two usable ranges were short (about 3.9 and 3.7 seconds). At tick 1223 a 37.5 ms display interval included 2.22 ms of extraction, 0.10 ms to render start, 7.98 ms acquiring the drawable and 26.97 ms from render start to the large commit excluding acquisition. Across the corresponding 37.27 ms window the render thread spent about 20.7 ms running, 13.2 ms blocked, 2.0 ms runnable and 1.1 ms preempted. The sampled frame does not establish a priority problem. Exclude attach and recording runs from performance comparisons.

In a separate 5,400-tick control, the hand-off after extraction averaged 0.062 ms with p99 0.162 ms. In a separate series with proc_pidinfo sampling, the probes showed bursts affecting several stages at once. For example, at tick 745 the mesh stage took 23.55 ms but its inner collection scope took 0.18 ms. The sampler itself had an 11 ms gap. We cannot assign that gap to a particular system or to OS preemption. The 120.83 ms outliers in G492 did not recur in the recorded windows.

**Rejected variants.** Moving both channel waits to their callers increased Donington camera intervals above 29 ms from 5 to 33. Dropping all positive clock corrections or skipping targets after short intervals traded some long intervals for more short/long alternation. Keep the G492 clock. Running Last locally and serializing the root render graph looked promising in short tests. In two long comparisons per track, serializing the graph alone raised camera counts from 3 to 15 on Donington and 9 to 13 on Istanbul. Combining the graph with local extraction gave 5 and 14, including a 54.17 ms Istanbul interval at tick 4066 with 41.72 ms to commit excluding acquisition. Keep only local extraction.

**Confirmation.** Base `da06b4a2`, one instrumented developer release `8a10eca65e49`, M4 on AC, macOS 15.7.7, Rust 1.99.0, Bevy 0.19.1, wgpu 29.0.4. No system sampler in these drives. Muted fullscreen BMW 320si under autopilot with 11 rivals, seed 0x5eed, Enhanced, Temporal 1512×945 → 3024×1890, F9, 120 Hz FIFO latency 2 and automatic pacing. A is G492, B changes extraction only. Donington A/B, B/A, B/A, A/B. Istanbul B/A, A/B, A/B, B/A. All 16 drives reached tick 5,400 with matching terminal pose and velocity per track, all five views, no focus losses and no missing presentation samples in the comparison.

Average per-run display FPS and stage means over ticks 500–5350. Pool percentiles and counts. Use successive actual display times. Camera windows cover −7 through +62 ticks at ticks 100–5350. Switches are 15 changes starting at tick 180 every 360 ticks. All events also include 14 rear views at multiples of 360 and returns 60 ticks later, counting overlapping windows once. An event window measures nearby delays regardless of cause.

| Metric | Donington A → B | Istanbul Park A → B |
| --- | ---: | ---: |
| Display FPS | 58.30 → 59.44 | 59.06 → 59.26 |
| Extraction mean ms | 1.239 → 1.134 | 1.114 → 1.058 |
| Extraction p99 ms | 2.384 → 1.667 | 2.088 → 1.556 |
| Render start to large commit excluding acquire ms | 8.64 → 7.65 | 7.72 → 7.50 |
| GPU span including waits ms | 17.21 → 17.06 | 17.01 → 16.80 |
| Acquire to display ms | 32.48 → 32.08 | 31.97 → 31.76 |
| Switch intervals above 29 ms | 14/3,932 → 4/3,994 | 9/3,950 → 5/3,966 |
| Of those, entering cockpit | 4 → 1 | 1 → 1 |
| All events above 29 ms | 35/10,736 → 16/10,922 | 18/10,830 → 14/10,862 |
| All events above 33.34 ms | 0 → 1 | 2 → 0 |
| All events worst interval ms | 33.33 → 37.50 | 50 → 29.17 |
| All events extraction above 3 ms | 10 → 0 | 4 → 0 |
| All events extraction max ms | 4.69 → 2.06 | 5.68 → 2.01 |
| All events display p99 ms | 25 → 25 | 25 → 25 |

**Sensitivity.** The first Donington control averaged 55.41 FPS and used paired pacing on only 17% of frames. Excluding that entire pair gives 59.26 → 59.52 FPS, 6 → 3 switch intervals above 29 ms and 9 → 13 across all events. The two arms then each have 14 intervals above 29 ms across ticks 100–5350. Do not attribute the full Donington gain to extraction. Across all four pairs the counts above 29 ms within just ±7 ticks of a view change were 4 → 0 and 1 → 2. Istanbul's all-event p99 time to commit excluding acquire rose from 12.39 to 13.81 ms. Extraction was more predictable. Rendering time still varied.

**Remaining delays.** Istanbul controls showed 50 ms intervals at ticks 1302 and 5072. The former had 21.48 ms in the mesh stage and the latter a 4.12 ms hand-off. Neither delay is proven fixed. In B, eight of nine remaining switch intervals above 29 ms had a GPU span above 25 ms. The worst Donington interval at tick 5051 followed a look back and included a 30.1 ms GPU span. Profile GPU work by view and test for queue overlap before changing pacing again. Stable 60 FPS remains open.

**Images.** Separate 1,910-tick runs at the 16 G487 ticks per track with one tick per frame, interpolation and F9 off. Matched tick, alpha, view and car and eye poses in 32 pairs. Median 8×8 luminance SSIM over rows 400–1887 was 0.99027 / 0.98999. Inspected both cockpit entries and the lowest scores (Donington tick 1500, Istanbul tick 360). No obvious missing track, cars or mirror content in those samples. This does not test all motion.

#### Spread sky filtering across four frames on Apple silicon (G494)

**Diagnosis.** The 25 ms threshold in G493 was elapsed GPU time from the start of the first command buffer of the main submission to completion of the presentation buffer. It includes waits and can overlap adjacent frames. It does not time one pass. Join the per-frame marker ring and sky work to native Metal command buffers and actual presentation callbacks by render frame, submission and drawable ID. Use the same timestamp layout for both arms. Never sum the overlapping pass times. Across the two initial drives, 32 of 33 camera-window spans above 25 ms coincided with sky updates. In the final controls this held for 163 of 166. The initial four-face step was especially expensive. Its mean GPU span was 25.88 / 25.35 ms (Donington / Istanbul), compared with 20.84 / 20.48 ms on publication. Even the preceding frame's presentation can overlap the next submission. Camera windows also include periodic updates unrelated to the change of view.

**Change.** On Apple silicon Macs [sky_filter.rs](../crates/grid-app/src/sky_filter.rs) starts a static daylight update at age 117 or on approach to the displacement bounds (122 m or 3.5 m vertical). [Bevy's generator](../third_party/bevy_pbr/src/light_probe/generate.rs) takes the same frozen mip chain, filters two diffuse faces per frame for three frames, then filters specular light and publishes both maps together. The [shader](../third_party/bevy_pbr/src/light_probe/environment_filter.wgsl) restores the face and local coordinates before seeding the same 1,024 samples per texel. Keep the 32×32×6 private texture. No additional frame queue, map or history blending. The source can be two frames older at publication. Count all three elapsed frames against expiry. Recheck the visible map while filtering and reject interrupted work on a binding, light or source change outside the existing limits. Retain the 4 m / 128 m hard bounds and the two-frame or full refresh on sudden movement. This changes neither the car reflection mode nor Temporal settings. Set `GRID_METAL_SKY_PAIRS=0` in a developer build for the G493 control.

**Screening.** Tested three-frame splits of 2+2+2 and 3+1+2 with specular filtering in the last frame. Both still showed long intervals before publication. Separating diffuse and specular work after a 4+2 split helped, but the four-frame path reduced camera GPU spans above 25 ms further (7 → 3 and 4 → 1 in the first screens). Inserting an idle frame after four faces moved long spans to the gap on Donington. Exclude one Istanbul idle-frame trial that lost focus. The initial four-frame implementation reduced camera GPU spans above 25 ms from 60 to 9 and 66 to 8 across three runs per arm and circuit. Use the independent final comparison below for the decision.

**Final comparison.** Base `46d10454`, same instrumented arm64 release `35e9ea344058` in both arms. M4 on AC, macOS 15.7.7, Rust 1.99.0, Bevy 0.19.1, wgpu 29.0.4. Muted fullscreen BMW 320si under autopilot with 11 rivals, seed 0x5eed, Enhanced, Temporal 1512×945 → 3024×1890, F9, 120 Hz FIFO latency 2 and automatic pacing. A uses G493 and B enables the four-frame path. Donington A/B, B/A, B/A, A/B. Istanbul B/A, A/B, A/B, B/A. All 16 drives reached tick 5,400 with matching terminal pose and velocity per circuit, all five views, no focus losses, missing presentation samples or reported invalid GPU intervals.

Mean per-run FPS and pooled stage statistics at ticks 500–5350. Pool counts from ticks 100–5350. A switch window runs from −7 through +62 ticks around each of 15 view changes at 180 + 360k. Rear windows cover the same range around 14 look-backs starting at 360 + 360k and the returns 60 ticks later. Count overlaps once. Display intervals use consecutive actual presentation timestamps.

| Metric | Donington A → B | Istanbul Park A → B |
| --- | ---: | ---: |
| Display FPS | 58.11 → 58.40 | 58.83 → 58.55 |
| GPU mean ms | 17.60 → 17.50 | 17.45 → 17.54 |
| GPU p99 ms | 24.18 → 22.35 | 24.31 → 22.33 |
| Acquire to display p95 ms | 40.77 → 40.49 | 40.09 → 39.94 |
| Display p99 ms | 25 → 25 | 25 → 25 |
| GPU spans above 25 ms, rear windows | 63 → 8 | 55 → 9 |
| GPU spans above 25 ms, switches | 17 → 3 | 31 → 2 |
| Display intervals above 29 ms, rear windows | 30/6,774 → 15/6,816 | 18/6,830 → 8/6,807 |
| Of those, while looking back | 6 → 5 | 8 → 2 |
| Of those, 0 to 62 ticks after return | 22 → 7 | 10 → 6 |
| Display intervals above 29 ms, switches | 14/3,911 → 10/3,931 | 5/3,939 → 3/3,910 |
| Worst display interval in rear windows ms | 50 → 33.33 | 33.33 → 29.17 |
| Display intervals above 29 ms, all measured ticks | 90 → 52 | 49 → 25 |

**Limits.** Rear-window GPU counts improved in every pair. Donington display counts varied (3/5/5/17 → 10/0/2/3). Removing the fourth pair leaves 13 → 12. The first candidate included a 33.33 ms frame at tick 731 with 25.87 ms from render start to commit excluding acquire and a 17.36 ms GPU span. At tick 783, CPU resource preparation took 21.48 ms. Investigate these CPU stalls separately. Istanbul rear-window counts were 5/4/4/5 → 1/3/1/3. Mean FPS fell slightly there. Neither circuit sustained 60 FPS.

**Images.** Separate 1,910-tick runs with one step per frame, interpolation and F9 off. Matched tick, alpha, camera, car and eye poses in 29 pairs per circuit including both sides of the rear-view transition. Median 8×8 luminance SSIM over rows 400–1887 was 0.98781 / 0.99166. Inspected both minima at tick 1440, cockpit returns at 1500 and Donington 1501. No obvious missing lighting, geometry or mirror content in those frames. These samples do not establish parity throughout motion.

#### Prepare mirror work items directly on Apple silicon (G495)

**Problem.** When a cockpit mirror becomes active, Bevy allocates bin inputs and prepares bind groups for the new view. The CPU already has both the packed mesh instances and the mapping from live bin slots to indirect command offsets. The shader normally reads these arrays to populate a list of work items.

**Change.** On Apple silicon Macs [cockpit.rs](../crates/grid-app/src/cockpit.rs) marks the mirror camera with `CpuUnpackBins`. For this view only, [Bevy's batch builder](../third_party/bevy_render/src/batching/gpu_preprocessing.rs) fills the existing contiguous upload in the same order as `unpack_bins.wgsl`. Map every instance through the offset table, including reused slots after a removal. Keep indexed and non-indexed counts, GPU culling, draws, the mirror resolution and update interval. Other views keep their GPU jobs. In a developer build use `GRID_CPU_UNPACK_BINS=0` for the control. `GRID_WBIB_ALWAYS_UPLOAD=1` also forces the original GPU path. [The GPU test](../crates/grid-app/tests/bin_buffer_upload.rs) compares the marked view against fresh unmarked renders through changes of mesh, index class, material, visibility and shadow views.

**Rejected experiments.** Moving all views to CPU unpacking (two pairs per circuit, release `1c5bb22e4cca`) saved entry work but increased the share of display intervals above 16.67 ms from 18.3% to 21.7% on Donington and 16.6% to 18.2% on Istanbul. In `660db4bd67c1` also tried advancing a late Metal deadline after alternating 25/8.33 ms or 20.83/12.5 ms intervals. One screening control stalled for 137.5 ms at tick 5121 on Donington, including 88.64 ms encoding. Exclude that entire screening series from the decision. In three independent pairs per circuit the combined variant reduced Istanbul's share above 16.67 ms from 19.1% to 17.0% but increased Donington's from 17.9% to 22.1%, including a 62.5 ms interval. Background load varied and free space stopped the series before pair four. Keep G492 timing unchanged.

**Mirror-only comparison.** Base `96493e3c`, instrumented arm64 release `0382ef9dceb3`, Rust 1.99.0, Bevy 0.19.1, wgpu 29.0.4. M4 on AC, macOS 15.7.7. Same muted fullscreen 12-car BMW races, seed, Enhanced Temporal 1512×945 → 3024×1890, F9, 120 Hz FIFO latency 2, automatic pacing and timing windows as G494. A disables the marker and B enables it. Donington A/B, B/A, B/A, A/B. Istanbul B/A, A/B, A/B, B/A. All 16 drives reached tick 5,400 with matching terminal pose and velocity per circuit, five views, 15 switches and 14 look-backs per drive, no reported focus losses or missing presentation samples in the measured range.

Mean per-run display FPS and pooled stage p99 at ticks 500–5350. Count actual display intervals at ticks 100–5350. Use −7 to +62 ticks around switches, rear views and returns, counting overlaps once. The cockpit subset covers three switches per drive. Entry costs are means for the first frame at each logged cockpit switch, 12 per arm per circuit. Count buffer, initialized buffer and texture creation calls through RenderDevice, not driver allocations. CPU time to commit is elapsed render time excluding drawable acquisition.

| Metric | Donington A → B | Istanbul Park A → B |
| --- | ---: | ---: |
| Entry resource creations | 118.5 → 18.0 | 142.2 → 18.3 |
| Entry bind group creations | 166.8 → 91.9 | 193.8 → 94.9 |
| Entry resource preparation ms | 1.97 → 1.15 | 2.10 → 1.24 |
| Entry CPU to commit ms | 12.89 → 11.01 | 11.97 → 11.12 |
| CPU to commit p99 ms | 14.80 → 14.37 | 14.87 → 13.79 |
| GPU span p99 ms | 22.37 → 22.16 | 22.12 → 22.30 |
| Display FPS | 58.70 → 58.67 | 58.75 → 58.71 |
| Display intervals above 16.67 ms | 4,141/19,729 → 3,581/19,713 | 3,876/19,658 → 3,697/19,655 |
| Display intervals above 29 ms | 53 → 23 | 38 → 23 |
| Above 29 ms around switches | 14/3,944 → 2/3,965 | 12/3,915 → 4/3,929 |
| Of those, around cockpit entry | 10/753 → 0/778 | 4/779 → 1/787 |
| Above 29 ms around rear views and returns | 9/6,847 → 4/6,840 | 10/6,850 → 7/6,825 |
| Worst rear interval ms | 33.33 → 41.67 | 33.33 → 33.33 |

**Limits.** Mean entry preparation fell in all eight pairs. The first entry display interval itself averaged 16.32 → 17.71 ms on Donington and 18.75 → 17.71 ms on Istanbul. Long camera-window intervals per run were 4/7/4/8 → 1/3/0/2 and 1/8/7/6 → 5/1/2/3. Mean FPS was essentially flat. At tick 425 of the second Donington B run, the 41.67 ms interval had 34.37 ms to commit excluding acquire, including 15.92 ms encoding, and a 16.72 ms GPU span. This was outside the cockpit. Investigate render thread waits during command recording separately. No sustained 60 FPS claim.

**Images.** Separate 1,910-tick runs using the G494 capture protocol. All 29 pairs per circuit matched the logged tick, interpolation, view and poses. Median 8×8 luminance SSIM over rows 400–1887 was 0.98768 / 0.98874. Both mirrors showed the expected scene after the return at tick 1500 in both comparisons. These sampled frames do not establish parity throughout motion.

#### Share the mapped lighting buffer on Apple silicon (G496)

[Row 512](FIDELITY_BACKLOG.md) follows [F1654](../log/F1654.md). The renderer already supplies the same `TIMELINE_LIGHT` buffer to every mapped ornament. An array of storage buffers forced Metal to create a bind group per material. Bind that one buffer directly at 113. Keep the texture arrays, material data, index stride and original lighting calculations. The slab allocator counts references and puts a different buffer in a separate slab. Dropping the last reference allows slot zero to be reused. See [the allocator test](../crates/grid-app/tests/shared_buffer.rs). Devices previously eligible for mapped bindless rendering also use the scalar binding. Only Apple silicon Macs newly qualify. The base material, texture array and non-uniform indexing checks still apply.

**Protocol.** Base `b7f92e54`, temporary arm64 release `e223759a9546`, M4 on AC, macOS 15.7.7, Rust 1.99.0, Bevy 0.19.1, wgpu 29.0.4. Use the G495 drive and timing protocol above. A sets `GRID_MAPPED_BINDLESS=0`, B uses the new default. In a separate 1,820-tick Donington census with `GRID_MATERIAL_CENSUS=1` and `GRID_WGPU_CMD_STATS=1`, the samples with 203 visible mapped assets used 203 groups in A and 21 in B. Sampling is by frame count and visibility can differ. The Mac slab limit remains 64 resources.

Run Donington AB, BA, BA, AB and Istanbul BA, AB, AB, BA. Follow with AB, BA on Istanbul to investigate its extra long frames. All 20 drives completed 5,400 ticks with matched terminal poses and velocities, 15 switches and 14 rear views per drive, no reported focus losses, missing display samples in the measurement window or invalid GPU samples. Use actual presentation times for FPS and display intervals. GPU span includes the separate presentation command buffer. CPU to commit excludes time acquiring the drawable. Pool stage samples over ticks 500–5350. Count intervals over ticks 100–5350.

| Metric | Donington A → B | Istanbul Park A → B |
| --- | ---: | ---: |
| Mean display FPS | 58.24 → 58.37 | 58.68 → 58.59 |
| CPU to commit mean ms | 9.31 → 9.02 | 8.78 → 8.66 |
| CPU to commit p99 ms | 16.72 → 14.59 | 13.76 → 13.66 |
| GPU span mean ms | 17.71 → 17.46 | 17.46 → 17.52 |
| GPU span p99 ms | 22.58 → 22.61 | 22.41 → 22.39 |
| Intervals above 16.67 ms | 4,464/19,544 → 3,316/19,602 | 5,252/29,449 → 5,423/29,393 |
| Intervals above 29 ms | 65 → 34 | 45 → 57 |
| Above 29 ms around switches | 14/3,921 → 6/3,925 | 11/5,894 → 8/5,882 |
| Above 29 ms around rear views and returns | 21/6,794 → 7/6,811 | 19/10,227 → 22/10,222 |
| Worst camera interval ms | 37.50 → 29.17 | 58.33 → 50.00 |
| Camera GPU spans above 25 ms | 23 → 17 | 20 → 18 |

**Interpretation.** CPU time to commit fell in eight of ten pairs. The clearest benefit is on Donington. Counts above 29 ms in camera windows by run were 3/6/19/7 → 3/3/5/2. Even excluding the third pair they were 16 → 8. On Istanbul they were 5/5/6/7/4/3 → 3/6/7/8/3/3. Istanbul's all-frame tail is a risk. Its first four pairs had 35 → 46 intervals above 29 ms and the follow-up had 10 → 11. Keep every pair. In pair four alone the counts were 11 → 20. B spent 20.67 ms preparing resources at tick 3725 with only 0.62 ms of CPU on the measured thread. A also stalled, e.g. 28.66 ms in submission with 0.02 ms of thread CPU at tick 5105 of pair one. This can include waiting on workers or scheduling delays. It does not identify a driver stall. Capture those workers and the main thread together next. Average FPS stayed close to baseline on both tracks and delivery still misses the 60 Hz budget.

**Rejected combination.** Release `deac99773df9`, two more reversed pairs per circuit. Both arms grouped indirect Metal resources by identical usage and stage flags at bind group creation. The control still declared them one at a time with mapped bindless off. The candidate combined mapped bindless with bulk `useResources` calls. FPS changed from 57.52 to 58.55 on Donington and 60.32 to 58.42 on Istanbul. Worst camera intervals rose from 29.17 to 50.00 ms and 33.33 to 50.00 ms respectively. Background CPU load varied. This comparison cannot isolate the cost of the bulk API. Omit the Metal backend experiment.

**Visual checks.** Separate 1,910-tick runs using the G494 capture protocol. Each of the 29 pairs per circuit matched the tick, interpolation, view and logged vehicle and camera poses. Median 8×8 luminance SSIM over rows 400–1887 was 0.98808 on Donington and 0.98757 on Istanbul. The rear view showed some brightness differences in the sky and bodywork on Istanbul at tick 1441. Both mirrors showed scenery at tick 1500. No missing track textures were apparent in the inspected frames. This does not establish exact parity in motion or on other platforms. Check Vulkan, DX12 and mobile GPU limits separately.

#### Metal worker waits and display cadence (G497)

**Trace.** Initial screening on `bec3c436`, arm64 release on M4, AC power, macOS 15.7.7, Rust 1.99.0, Bevy 0.19.1, wgpu 29.0.4. Correlate each view with its simulation tick at extract, each encoder finish with its worker's wall and thread CPU clocks, the main queue commit with the corresponding GPU completion, and each drawable with its actual presentation callback. Measure the join from entering the pending buffer collection to its return. A negative start offset means the last job to finish had already started. Do not add concurrent worker durations to frame time.

In the first Istanbul control (`d9f71035dd85`), the join averaged 1.775 ms. The last job started 0.002 ms after entry on average, took 1.756 ms including 1.694 ms on CPU, and left 0.017 ms until return. The common cost was finishing commands. Raising thread priority would not remove that work. At tick 2619, however, the display interval reached 37.5 ms with a 1.20 ms join. The mesh stage alone took 22.56 ms. At tick 2683 resource preparation took 17.76 ms and the join took 1.97 ms.

**Changes under test.**

- Start finishing opaque draws on the compute pool before recording transparency in the primary packed Temporal view on Apple silicon. Keep the existing command order, single submission and cockpit fallback. Respect `GRID_VIEW_OVERLAP=0`, `GRID_METAL_SPLIT=0`, parallel finish and the scaler's live fallback state.
- Group eight indirect buffer writes per phase into one worker task on Apple silicon Macs. Keep separate phases parallel. `GRID_METAL_GROUP_INDIRECT=0` restores the per-buffer path.
- In the paired Metal clock, detect a single 120 Hz refresh followed by three in the two latest measured intervals ending at k−2. If k−1 takes one refresh again, the old deadline can force k to take three. Allow k one refresh earlier only for that sequence. Use the existing 0.7 ms allowance and the same validity and deadline bounds. Keep G492 for a lone catch-up. Test the clock with `cargo test --release -p grid-app --test metal_passes cadence`.

**Screening.** Starting work before transparency shortened the join but by itself increased the share of intervals above 16.67 ms on Istanbul from 21.2% to 26.2%. Disabling paired presentation reached 60.22 FPS with 31% over budget. Reject that trade. Also omit earlier finish at view end, changing which job the joining thread runs, a cut before postprocessing and grouping per-view instance uploads. Short individual trials guide selection only.

**After merging main.** Use `dde346ff` (includes `9cc0a46d`) and one temporary instrumented release `7b2b26c23c9a` with run-time selection. The new crowd, damage and detail changes are present in every arm. Follow G495 with BMW 320si, 11 opponents, seed `0x5eed`, muted fullscreen Enhanced, Temporal 1512×945 to 3024×1890, FIFO depth two, automatic pacing, 120 Hz, F9. Each drive runs 5,400 simulation ticks on autopilot. Change camera at 180 and every 360 ticks thereafter, look back for 60 ticks every 360 starting at 360. Use display intervals at ticks 100–5350. Count from seven ticks before to 62 after each change, look and return. Pool stage samples over ticks 500–5350. Average the seven per-drive display FPS values. GPU span includes presentation and CPU to commit excludes acquisition. Extra probes and the camera script run in both arms and are absent from the shipped code.

A is the merged baseline, B combines all three changes, C omits early opaque finish from B and U disables mapped material batching in B. Run Donington ABU, AB, BA, UBA, BCA, CAB, ABC and Istanbul UBA, BA, AB, ABU, ACB, BAC, CBA. All 38 completed drives had matching terminal states per track, 15 camera changes and 14 rear views each, no reported focus loss, and valid GPU and display records in the measured window. Two interrupted Istanbul C attempts lost focus and were rerun. Keep every completed pair including the slowest. A repeated pair below means four consecutive intervals of 8.33, 25, 8.33 and 25 ms rounded to the nearest 1/240 s. Overlapping occurrences count.

| Metric, A → B | Donington | Istanbul Park |
| --- | ---: | ---: |
| Mean display FPS | 58.74 → 58.13 | 58.66 → 58.73 |
| Median drive FPS | 58.75 → 58.86 | 58.53 → 58.68 |
| CPU to commit mean ms | 8.58 → 8.39 | 8.42 → 8.16 |
| CPU to commit pooled p99 ms | 14.54 → 18.75 | 13.96 → 14.57 |
| Indirect parameter writes mean ms | 0.219 → 0.155 | 0.237 → 0.150 |
| Join mean ms | 1.721 → 1.329 | 1.617 → 1.237 |
| Join p99 ms | 3.475 → 2.921 | 3.264 → 2.600 |
| Sum of encoder CPU times mean ms | 4.61 → 4.78 | 4.39 → 4.65 |
| GPU span mean ms | 17.51 → 17.41 | 17.57 → 17.36 |
| GPU span p99 ms | 22.52 → 22.28 | 22.47 → 22.39 |
| Acquire to display p95 ms | 40.81 → 40.56 | 40.81 → 39.20 |
| Repeated short/long pairs | 1,650 → 91 | 1,110 → 24 |
| Intervals over 16.67 ms | 7,664/34,520 → 6,181/34,205 | 7,909/34,307 → 6,348/34,352 |
| Intervals over 29 ms | 115 → 233 | 161 → 94 |
| Over 29 ms around switches | 37/6,915 → 42/6,867 | 18/6,878 → 20/6,865 |
| Over 29 ms around look and return | 19/11,993 → 64/11,873 | 58/11,934 → 24/11,944 |
| Worst camera interval ms | 37.50 → 37.50 | 70.83 → 41.67 |
| Camera GPU spans over 25 ms | 30 → 26 | 30 → 20 |

**Decision and regressions.** Keep B for the shorter join in all 14 pairs, lower mean CPU to commit in 12, and fewer missed 60 Hz intervals overall on both circuits. It spends more total worker CPU to overlap work. The FPS and long-frame results depend on the run. Donington had 16/8/14/14/56/2/5 → 171/7/7/29/3/5/11 intervals over 29 ms. In B's first drive the mesh stage exceeded 5 ms 110 times and preparation did so 52 times. This coincided with 53.37 FPS. Background load varied, with no external process samples for this drive, so attribution remains open. Istanbul had 9/10/6/8/79/40/9 → 18/6/18/16/0/29/7. Its median drive actually had more such intervals (9 → 16). The aggregate improvement mainly came from two severe baseline runs. Neither result establishes stable 60 FPS.

**Controls.** In the last three rounds, C → B changed mean CPU to commit from 8.53 → 7.91 ms on Donington and 8.43 → 7.80 on Istanbul. Join time fell from 1.73 → 1.28 and 1.64 → 1.21 ms. C → B had 59 → 19 and 26 → 36 intervals over 29 ms. In rounds one and four only, U → B had 20 → 200 on Donington and 130 → 34 on Istanbul. Both comparisons include severe slowdowns. No consistent case for reversing G496 or for a circuit-specific switch. Keep row 512 open for cross-platform checks.

**Remaining stalls.** Only one of Istanbul B's 94 long intervals coincided with a join over 5 ms. In 39 the gap between main commits exceeded 25 ms. At tick 3096 a 41.67 ms interval had 14.60 ms in the mesh stage, 0.60 ms at join and a 46.5 ms commit gap. In other frames the GPU was ready in time. In the first Istanbul A of the three-way comparison, 55 of 79 long intervals had GPU completion within 16.67 ms of the previous presentation. Next, time individual mesh and instance upload workers, record off-CPU intervals and compare under matched external load. Separate late commits from drawable delays after GPU completion. Retest the bumper-to-bonnet transition and rear returns before claiming a tail fix.

**Images.** Separate 1,910-tick runs following G494. Check 29 matched ticks per track including camera changes, rear views and returns. Compare the logged poses and interpolation and require a positive presentation interval at each sampled tick. The first Istanbul B lost presentation records after tick 1757 and produced five black captures. Cause unknown. Both repeat drives produced all 29 valid samples. Median 8×8 luminance SSIM over rows 400–1887 was 0.98706 on Donington and 0.98831 and 0.98844 in the Istanbul repeats. Slight brightness differences were visible in the rear view at Istanbul tick 1440. Spoiler and track geometry remained visible there and the smoke was present at tick 1860. These samples cannot rule out intermittent faults.

#### Metal mesh preparation, instance uploads and presentation (G498)

**Donington investigation.** Compare G497 on `c6718049` with its three changes disabled together in a temporary arm64 release (`a6daa78fa532`). Four pairs alternating order under heavy background load (roughly 4.4–5.9 other CPU cores sampled) gave 57.15 → 57.02 display FPS, 27.4% → 30.7% above 16.67 ms and 81 → 85 intervals over 29 ms, including 36 → 36 near camera actions. G497 reduced CPU to commit from 8.69 to 8.17 ms and encoder join from 1.67 to 1.21 ms. Of those 85 long intervals, 35 had resource preparation above 2 ms. Only two had mesh collection above 2 ms and two had instance uploads above 2 ms. The GPU had not completed the separate presentation command buffer within 16.67 ms of the previous display in any of the 85.

A short G497 control reproduced 53.07 FPS and 61 intervals over 29 ms, with 44 overlapping preparation above 2 ms. Moving small mesh queues or the first producer onto the caller, moving current input uploads there, skipping repeat dirty-bit atomics and disabling early finish in combination gave no reliable case for adoption. Two starts that lost focus were excluded. The short trials varied widely in external load. The original 171-interval outlier lacks process samples and remains unattributed.

**Changes retained on Apple silicon Macs.** The current input buffer finished last in 4,586 of 4,751 sampled upload scopes in one Donington drive. Reduce the dirty unit for instance inputs from 256 to 32 elements and leave the culling page size alone. Under fragmentation, bridge the cheapest gap instead of copying the whole buffer on the ninth range. Preserve the eight-write cap, merge one-page gaps as before and still upload everything after reallocation. Avoid dispatching empty work item uploads. Keep the output allocation check on the caller for empty late pairs and retain late work for occlusion culling. No geometry, shader, resolution or draw order changes.

**Control series.** M4 on AC, macOS 15.7.7, Rust 1.99.0, Bevy 0.19.1, wgpu 29.0.4. Use the G497 protocol above with 5,400 ticks, 15 camera switches and 14 looks and returns per drive. All 26 timed drives in one instrumented release (`2ef208d344f8`) kept focus, agreed on terminal state per circuit and reported no lost or invalid GPU samples. A is G497, B adds the upload changes, C adds an experimental presentation deadline to B. Donington order ABC, BCA, CAB, AB, BA. Istanbul Park CBA, ACB, BAC, BA, AB. Use actual drawable presentation intervals at ticks 100–5350 and the G497 camera windows. Use ticks 500–5350 for stage means, percentiles and the mean of per-drive display FPS. CPU to commit excludes drawable acquisition. GPU spans extend through the presentation command buffer. Upload bytes cover dirty range writes of inputs and bounds, not all GPU traffic.

| Five pairs, A → B | Donington | Istanbul Park |
| --- | ---: | ---: |
| Display FPS, mean | 58.22 → 59.04 | 59.05 → 58.77 |
| Display FPS, median | 58.94 → 59.06 | 59.31 → 59.30 |
| Intervals over 16.67 ms | 3,745/24,479 → 3,286/24,800 | 4,205/24,662 → 3,863/24,534 |
| Intervals over 29 ms per drive | 77/3/6/3/3 → 10/1/2/2/3 | 55/12/6/1/4 → 73/8/9/4/4 |
| Over 29 ms around switches | 20 → 1 | 12 → 12 |
| Over 29 ms around looks and returns | 18 → 8 | 29 → 37 |
| Worst camera interval, ms | 33.33 → 33.33 | 50.00 → 54.17 |
| Mesh stage, ms | 1.607 → 1.460 | 1.470 → 1.475 |
| Resource preparation, ms | 1.151 → 1.022 | 1.100 → 1.055 |
| Instance write scope, mean / p99 ms | 0.373 / 0.926 → 0.320 / 0.688 | 0.363 / 0.897 → 0.316 / 0.754 |
| Spawned upload jobs per frame | 20.72 → 11.50 | 20.73 → 11.50 |
| Range writes, KiB per frame | 1,363 → 1,135 | 1,230 → 872 |
| CPU to commit, mean / p99 ms | 8.315 / 17.455 → 7.519 / 11.939 | 7.750 / 15.846 → 7.789 / 16.451 |
| GPU span, mean / p99 ms | 17.254 / 22.409 → 17.184 / 22.158 | 17.166 / 22.190 → 16.985 / 22.335 |

**Load sensitivity.** Sum other processes' CPU percentages sampled every five seconds including startup. Round one averaged 333% → 184% on Donington and 357% → 405% on Istanbul, versus 120–167% in rounds two through five. This is a rough indicator of contention. In the four lighter pairs the write scope still fell from 0.346 to 0.325 ms and 0.339 to 0.304 ms. FPS was essentially flat (59.01 → 59.04 and 59.56 → 59.45). Intervals above 29 ms fell from 15 to 8 and rose from 23 to 25 respectively. Around camera actions they fell from 8 to 4 and 8 to 6. The share over 16.67 ms changed from 11.9% to 12.2% and 13.9% to 12.3%. Retain B for less data movement and cheaper preparation. The large Donington tail difference in the full sample cannot be assigned to B alone. Istanbul still has occasional stalls under load.

**Display timing.** Separate the end of the main submission from the end of the presentation command buffer. On Donington A, 61 of 92 intervals above 29 ms had finished the main submission by the 16.67 ms budget, but none had finished presentation work by then. CPU to commit exceeded 12 ms in 89 of 92, mesh stage exceeded 4 ms in 29 and instance uploads exceeded 2 ms in two. In B, 2,810 of 3,286 Donington misses and 2,807 of 3,863 Istanbul misses finished presentation work by the budget, but none of the 18 and 98 intervals above 29 ms did. These timings overlap and a completion just before the deadline does not guarantee scanout.

In B, compare intervals up to 16.67 ms with those above 29 ms. Median CPU to commit grew from 7.46 to 18.95 ms on Donington and 7.14 to 18.60 ms on Istanbul. The median gap between main and presentation GPU end timestamps rose from 4.69 to 5.16 ms and 4.66 to 5.21 ms respectively. Its p95 grew from 5.84 to 10.52 ms and 5.91 to 10.49 ms. This gap can include work between submissions, scheduling and waiting on the timed present. It is not a measurement of copy cost. In smaller misses, 409 Donington frames and 341 Istanbul frames had at least 4 ms to spare after presentation GPU completion. Distinguish the requested Metal deadline from when the frame actually appeared.

C advanced the paired deadline correction from −1.875 ms to −4.167 ms after a 12.50 / 20.83 ms sequence. Across rounds one through three B → C raised the share above 16.67 ms from 13.4% to 22.2% and 16.8% to 28.4%. The p99 from final GPU completion to display increased from 11.75 to 12.54 ms and 11.42 to 12.71 ms. Long intervals with the final GPU work complete by budget rose from zero to 13 and zero to nine. Reject C. Next trace the gap between main and presentation submissions, including intervening copies and CPU scheduling. Separate this from smaller misses where the drawable is ready several milliseconds early. Repeat under matched load before changing deadlines.

**Image checks.** Separate muted runs with interpolation off and at most one tick per frame. Matched 29 image pairs on each circuit by tick, drawn tick, alpha and logged vehicle and camera state. All had display callbacks. Median / minimum 8×8 block luminance SSIM at 3024×1890 over rows 400–1887 was 0.9893 / 0.9579 on Donington and 0.9901 / 0.9738 on Istanbul. Visual checks at Donington tick 1620 and Istanbul ticks 360 and 1080 showed no obvious missing objects. These samples do not establish pixel identity or rule out transient defects.

#### CPU scheduling and Metal presentation timestamps (G499)

**Correction to G498.** The last command buffer in a submission need not have the latest GPU end timestamp. The 4–10 ms gap in G498 starts at the end of the last submitted buffer. It includes other GPU work still in flight. Use the maximum of the individual Metal command buffers' `GPUEndTime` values before comparing with the presentation command buffer and `MTLDrawable.presentedTime`. The latter remains the display metric. Durations overlap.

**Per-buffer check.** On `5cbe20b4`, temporary arm64 release `97ee54ec7f3b`, M4 on AC, macOS 15.7.7, Rust 1.99.0, Bevy 0.19.1, wgpu 29.0.4. Separate 2,200-tick BMW drives on each circuit with a completion handler on every buffer. Use ticks 500–2150 and submissions of at most 100 buffers to keep the temporary start and end event types disjoint. Excluded 48 of 1,509 Donington samples and 44 of 1,431 Istanbul samples for that limit. The remaining submissions had complete callbacks. The penultimate buffer finished latest in 1,420 of 1,461 and 1,348 of 1,387 respectively. The final buffer finished latest in all other cases.

| Mean interval in milliseconds | Donington | Istanbul Park |
| --- | ---: | ---: |
| Last submitted buffer end to presentation buffer end | 4.897 | 5.353 |
| Last submitted buffer end to latest GPU end | 4.884 | 5.339 |
| Latest GPU end to presentation buffer end | 0.013 | 0.015 |
| Presentation buffer end to actual display | 6.04 | 4.35 |

The last row includes display cadence and compositor timing. The extra callbacks and background load in these two diagnostic runs preclude a throughput comparison. In the later runs sample just the final two end times and take their maximum as an estimate. Use actual presentation timestamps for interval counts.

**Scheduling.** Record System Trace with `xcrun xctrace record --template "System Trace" --attach <pid> --time-limit 8s` during two separate drives. Export the thread-state table. The trace start metadata included several seconds before usable scheduling records. Align the first half by matching the thread IDs and running intervals of the encoder jobs that finished last with their monotonic timestamps. Check the fit against per-thread CPU clocks on held-out jobs. Mean absolute error was under 0.006 ms in both samples. Do not mix these runs into timed comparisons.

In 289 Donington and 280 Istanbul frames (4.84 and 4.69 seconds), the last worker ran for 1.47 of 1.59 ms and 1.06 of 1.08 ms on average. Its work could start before the join. The render caller spent 0.50 / 0.49 ms runnable and 0.21 / 0.15 ms preempted before the main commit. From render start through the presentation commit it entered the runnable state about 65 / 62 times per frame, including about 19 times during resource preparation. The trace windows were short and missed the worst stalls. They motivate testing fewer scheduler handoffs, without assuming worker priority is the cause.

**Screening.** E skips the separate final submission when no screenshot or GPU readback is requested. S uses wgpu's optional no-shared-event path. J bypasses tasks for already finished buffers and R reverses enqueue order while restoring submission order. Also try three and five compute threads instead of four. Eighteen 2,310-tick runs on both tracks including E+S did not show a reliable overall benefit from these changes alone. The sampled CPU use of other processes varied from roughly 1 to 6 cores across the session. Do not interpret differences in single drives as causal.

In a second temporary build (`752cc1485672`), K runs the outer Render schedule on the render thread only for one already configured window. Leave surface creation, resizing and present mode changes on the original executor. Keep parallel queries, nested scopes and command encoder jobs. W clamps valid paired deadlines 26–30 ms ahead to just under 26 ms. Y accepts them as given. Sixteen 2,430-tick runs screened A (unchanged), K, K+E, K+W, K+Y and Y. K lowered the process context switch count but took longer to reach the main commit. Check the trade in longer runs.

**Long control runs.** Use the G498 settings and windows on the same `5cbe20b4` base. Muted fullscreen BMW 320si with 11 opponents, Enhanced Temporal 1512×945 to 3024×1890, FIFO depth two, 120 Hz display, automatic pacing, F9 and seed `0x5eed`. Each 5,400-tick drive had 15 switches and 14 looks with returns, all 28 look transitions within three ticks of their intended time. Terminal pose and velocity matched per track. Count actual display intervals at ticks 100–5350. Average the per-drive FPS from ticks 500–5350 and pool timings in that range. Process CPU and context switch counts use one-second game counters after warm-up.

Four arms in each complete block. Donington ran A, K+E, W, E. Istanbul Park ran E, W, K+E, A then W, A, E, K+E. Two other complete Donington runs (K+E, E) lack the matching controls and are excluded from this table. Exclude two interrupted drives with lost focus. The Mac started on AC and later switched to battery. The exact transition is unknown. Use these as screening results, particularly the single complete Donington block.

| Track | Arm | Display FPS | Over 16.67 ms | Over 29 ms (camera) | CPU to commit, ms | CPU cores | Switches per reporting window | GPU end to display p99, ms |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Donington | A | 58.28 | 15.75% | 5 (4) | 7.66 | 2.07 | 53,168 | 11.08 |
| Donington | K+E | 58.56 | 13.61% | 8 (4) | 8.14 | 2.01 | 41,732 | 11.70 |
| Donington | W | 58.55 | 14.08% | 4 (3) | 7.66 | 2.11 | 53,460 | 14.06 |
| Donington | E | 58.51 | 17.68% | 7 (6) | 7.74 | 2.09 | 53,260 | 11.72 |
| Istanbul Park | A | 59.13 | 16.07% | 9 (8) | 7.35 | 1.92 | 50,644 | 11.59 |
| Istanbul Park | K+E | 58.59 | 16.85% | 12 (4) | 7.82 | 1.83 | 38,822 | 11.31 |
| Istanbul Park | W | 58.88 | 13.52% | 15 (10) | 7.34 | 1.94 | 52,074 | 14.41 |
| Istanbul Park | E | 58.77 | 15.17% | 15 (4) | 7.56 | 1.93 | 50,648 | 11.33 |

**Decision.** K+E reduced context switches and total CPU use but increased elapsed CPU time to commit by about 0.48 ms on both tracks and raised long interval counts overall. W reduced the fraction over budget but increased p99 delay after GPU completion by about 2.9 ms on both circuits. In 142 of the 154 Donington W intervals that missed with at least 4 ms of GPU headroom and a requested deadline beyond budget, the sequence was 12.50 / 20.83 / 12.50 / 20.83 ms. E alone removed an empty submission but did not consistently improve the critical path. Keep the existing defaults. No encoder reordering, event removal, new scheduling policy or clock adjustment shipped.

**Next investigation.** In the second Istanbul A run at tick 5246, the 66.67 ms interval included 62.93 ms from render start to commit excluding acquisition, 16.24 ms in the mesh stage and 35.33 ms from the graph marker to the encoder join. The join took 2.11 ms. In Istanbul E at tick 3772, a 112.50 ms interval included 85.84 ms in the mesh stage with just 0.82 ms at join and 3.17 ms from presentation buffer end to display. No simultaneous system trace identifies the reason for either stall. Instrument individual systems between ExtractCommands and Specialize and the recording of each view, including their thread CPU and wall times. Keep early-ready display misses separate from these stalls. Repeat on stable power before re-evaluating the trade.

#### Geometry and command recording stalls on Metal (G500)

**Completed G499 series.** Added the other 18 drives in the same instrumented arm64 binary `752cc1485672` on `5cbe20b4`, before the merge with main. Keep the G499 settings, timing windows and arm definitions. The four orders were A/KE/W/E, KE/E/A/W, E/W/KE/A and W/A/E/KE on Donington and E/W/KE/A, W/A/E/KE, A/KE/W/E and KE/E/A/W on Istanbul Park. This includes the previously unpaired Donington drives. Power changed across the series and the battery was discharging throughout the last 18. Other processes sampled roughly 1.0–3.3 CPU cores per drive. Treat the results as screening, especially block two on Donington which spans the break.

All 32 drives reached 5,400 ticks with matching terminal state per circuit, no focus loss and no reported bad or lost GPU intervals. The 480 camera changes were within two ticks of schedule. All 448 looks and returns were within three ticks. Matched 79,755 / 79,566 display intervals to all render starts in the measurement range. Count actual display intervals above 29 ms over ticks 100–5350. The camera column includes switches, looks and returns using the G497 windows. CPU is render start to commit excluding acquisition. Display delay is from presentation buffer GPU end to actual presentation. The last three columns and per-drive FPS use ticks 500–5350.

| Circuit | Arm | Mean FPS | Over 16.67 ms | Over 29 ms | Near camera actions | Mean CPU ms | Mean display delay ms | p99 display delay ms |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Donington | A | 59.38 | 9.03% | 18 | 13 | 6.64 | 6.95 | 12.18 |
| Donington | E | 59.24 | 12.00% | 13 | 12 | 6.88 | 6.99 | 12.47 |
| Donington | KE | 59.28 | 8.96% | 12 | 5 | 7.36 | 6.91 | 12.22 |
| Donington | W | 59.37 | 8.29% | 9 | 4 | 6.56 | 9.32 | 15.78 |
| Istanbul Park | A | 59.50 | 10.74% | 15 | 13 | 6.57 | 7.27 | 12.59 |
| Istanbul Park | E | 59.35 | 9.89% | 15 | 4 | 6.61 | 7.24 | 12.56 |
| Istanbul Park | KE | 59.25 | 11.77% | 14 | 4 | 6.98 | 7.12 | 12.88 |
| Istanbul Park | W | 59.40 | 8.42% | 16 | 10 | 6.56 | 9.23 | 15.43 |

**Decision.** KE cut involuntary context switches by 22% / 25% and had fewer long intervals near camera actions. It took longer to commit in every pair on each track. W traded fewer misses for higher display latency on both tracks. E had mixed effects on slow frames. In just the last two blocks A averaged 59.76 / 59.88 FPS. E had five versus three long intervals on Donington and zero versus six on Istanbul. Keep the existing defaults.

**Where to investigate.** Across all arms, the presentation buffer had finished within one frame budget of the previous display in only 2/52 and 1/60 intervals over 29 ms. The mesh stage exceeded 5 ms in 13 / 20 of the long intervals, the graph marker to encoder join exceeded 5 ms in 23 / 33 and both occurred in 7 / 11. Join itself exceeded 5 ms in only 3 / 6. The mesh window includes applying extracted commands through specialization. The graph window includes scheduling and recording work before waiting for encoder completion. Neither measures one function.

For each of the main thread, four workers and render thread, bracket the stage with the closest earlier and later timestamps on that same thread. Sum the differences of thread CPU clocks across those six threads. This intentionally includes work outside the stage. It estimates an upper bound on the CPU used by these threads, excluding any unobserved threads. Do not subtract CPU timestamps from different workers.

| Circuit and arm | Tick | Display interval ms | Stage | Wall ms | Bracketing CPU sum ms |
| --- | ---: | ---: | --- | ---: | ---: |
| Donington E, fourth block | 3988 | 91.67 | Mesh | 47.06 | 8.96 |
| Istanbul E, second block | 3772 | 112.50 | Mesh | 85.84 | 16.38 |
| Istanbul A, second block | 5246 | 66.67 | Mesh | 16.24 | 7.31 |
| Istanbul A, second block | 5246 | 66.67 | Graph | 35.33 | 12.50 |

The bracketing sum was below wall time in 8 of 26 mesh and 3 of 21 graph spans over 10 ms. Those stalls cannot be explained solely by computation on the six threads. The other spans are inconclusive. The three worst mesh examples above also reported zero freshly prepared mesh assets in the corresponding worst render frame. Streamed vertex updates continued. Distinguish blocked dependencies from runnable threads awaiting CPU time with per-system wall and CPU clocks and an overlapping scheduler trace before changing worker counts or submission order.

#### Mesh streaming and render system clocks on Metal (G501)

**Per-system diagnosis.** On `89e29c23` (same runtime as `0ef4a30e`), use a temporary arm64 build `b693f1cb35e0` with Bevy system names. Sample monotonic and thread CPU clocks around individual scheduled systems and keep spans of at least 140 µs. Run Istanbul then Donington with the G499 camera protocol. Systems can overlap or nest. The times below describe individual occurrences in two diagnostic drives. Do not compare FPS with the release controls.

- In the 50 ms interval at tick 3525 on Donington, the mesh stage took 20.02 ms. Stream upload took 7.78 ms with 0.52 ms of calling-thread CPU. Shader buffer preparation took 6.34 / 0.13 ms and visible entity collection 5.62 / 0.32 ms. At tick 4318 the camera driver took 11.33 / 4.46 ms including early prepass at 4.95 / 1.50 ms.
- On Istanbul at tick 1230 mesh collection took 7.63 / 0.59 ms. At tick 3260 the 50 ms interval included 5.15 / 0.07 ms in GPU-culled mesh collection and 3.91 / 0.17 ms in track grading inside the camera driver. Calling-thread time excludes work on other threads. These delays span unrelated systems. There is no evidence for attributing all stalls to copying vertices or finalizing encoders.

**Screening.** One switchable arm64 release `dbd52269d5c2` without the per-system clocks. M4 on AC, macOS 15.7.7, Rust 1.99.0, Bevy 0.19.1, wgpu 29.0.4. Use the G499 settings, BMW, 11 opponents, Enhanced Temporal at 1512×945 to 3024×1890, F9, fullscreen FIFO depth two, automatic pacing, 120 Hz, muted autopilot with seed `0x5eed`. Six 2,310-tick runs per circuit, A, M, B, MB, Q, MBQ on Donington and reverse order on Istanbul Park.

- M replaces the scratch queue write with a pool of up to four CPU-mapped copy sources, each capped at 4 MiB. Copy the same prefix at offset zero, unmap, preserve all per-mesh copies and request a remap on submission. Reuse only after a successful callback. Keep the queue path for oversized or unavailable slots. This can add up to 16 MiB alongside the scratch allocation.
- B defers finishing the stream encoder to the ordered parallel join. Neither B alone nor MB consistently beat M in CPU time to commit. Q polls explicitly at graph start only if the next timestamp slot is still occupied. Q shortened mean graph time by 0.16 / 0.20 ms but raised mean CPU time after commit by 0.12 / 0.25 ms. MBQ had high external load and 12 / 5 intervals over 29 ms against 1 / 1 for A. Do not promote B or Q from this screen.

**Long pairs.** Four A/M pairs per circuit, Donington AM, MA, MA, AM and Istanbul MA, AM, AM, MA. Each drive completed 5,400 ticks with 15 changes of view, 14 rear views with returns, matching terminal state per circuit, no focus losses or reported invalid or lost GPU samples. Exclude two interrupted attempts on Donington. Use the same camera windows, display bounds and stage statistics as G500. Other processes sampled approximately 1.3–2.4 CPU cores. Compare only within this build.

| A → M | Donington | Istanbul Park |
| --- | ---: | ---: |
| Mean display FPS | 58.469 → 58.474 | 58.742 → 58.889 |
| Mean mesh stage, ms | 1.577 → 1.461 | 1.604 → 1.426 |
| p99 mesh stage, ms | 3.534 → 3.215 | 3.258 → 2.819 |
| CPU to commit excluding acquisition, ms | 8.131 → 7.797 | 8.398 → 7.905 |
| Graph to join, ms | 2.807 → 2.732 | 2.968 → 2.842 |
| Encoder join, ms | 1.364 → 1.277 | 1.409 → 1.350 |
| GPU span through presentation, ms | 17.600 → 17.753 | 17.837 → 17.600 |
| Display intervals over 16.67 ms | 3,064/19,656 → 3,729/19,650 | 3,063/19,660 → 3,129/19,708 |
| Over 29 ms | 25 → 33 | 31 → 34 |
| Over 29 ms near camera actions | 13 → 19 | 15 → 20 |
| Over 35 ms | 0 → 4 | 1 → 8 |
| p95 acquisition end to display, ms | 39.66 → 41.21 | 38.51 → 37.22 |

In pair order, M minus A display FPS was −0.52, +0.35, +1.35, −1.17 on Donington and +0.09, −0.03, +0.86, −0.33 on Istanbul (rounded per run). Mean mesh time fell in all eight pairs. Queue writes per render frame for mesh streaming dropped from 1.00 to approximately 0.04 / 0.00. The same bytes still need to reach their final buffers. CPU savings did not give a reliable display improvement. Long intervals near camera actions increased overall. The worst Istanbul cluster alone accounted for much of the difference.

**Outliers.** On Istanbul M in pair four at tick 5242, a 100 ms display interval included 12.41 ms in meshes, 14.63 ms in preparation and 32.44 ms before the encoder join. The G500 thread brackets summed to 16.41 ms of CPU during that graph span. The join took 13.36 ms with 10.88 ms off CPU for the last worker. On Donington M in pair four the 108.33 ms interval at tick 104 was outside camera windows. The mesh stage took just 1.93 ms. Queue and sort took 33.95 and 35.75 ms. These cases do not isolate the mapped buffer path as the cause. Retain them in the comparison.

**Images.** Separate 1,910-tick runs, 29 pairs per circuit with matching tick, interpolation, vehicle and camera poses. Median 8×8 luminance SSIM over rows 400–1887 was 0.98900 / 0.98865. The rear wing and fencing remained visible in the reviewed rear views at Donington tick 720 and Istanbul tick 1440. Slight brightness differences were visible. These samples do not establish parity throughout motion.

**Repeatability check.** Add two pairs per circuit on AC in the same binary and configuration, MA then AM on Donington and AM then MA on Istanbul Park. All eight finished with matching terminal states, 15 switches and 14 looks with returns each, no focus losses or reported GPU sample errors. External load sampled 1.7–2.8 other cores. In these extra pairs alone M had 17 versus 17 long intervals near camera actions on Donington and 3 versus 6 on Istanbul Park. The 100 ms stall did not recur. Keep the original pairs in the final totals below.

| All six pairs per circuit, A → M | Donington | Istanbul Park |
| --- | ---: | ---: |
| Mean display FPS | 58.33 → 58.06 | 58.66 → 58.82 |
| Mean mesh stage, ms | 1.658 → 1.576 | 1.647 → 1.468 |
| p99 mesh stage, ms | 3.691 → 3.466 | 3.326 → 2.850 |
| CPU to commit excluding acquisition, ms | 8.450 → 8.409 | 8.502 → 8.056 |
| Graph to join, ms | 2.926 → 2.954 | 2.985 → 2.891 |
| Encoder join, ms | 1.406 → 1.380 | 1.438 → 1.384 |
| GPU span through presentation, ms | 17.714 → 17.880 | 17.896 → 17.728 |
| Display intervals over 16.67 ms | 5,244/29,404 → 6,284/29,275 | 4,532/29,447 → 4,909/29,530 |
| Over 29 ms near camera actions | 30 → 36 | 21 → 23 |
| Over 35 ms anywhere | 1 → 6 | 4 → 8 |

Mean mesh time fell in eleven of twelve pairs. The CPU benefit on Istanbul Park survived the repeats. Display intervals above budget became more frequent in aggregate on both circuits, so the results still do not support enabling the pool.

**Decision.** Leave the runtime unchanged. The local pool implementation passed the isolated Metal readback test covering all slots in flight, reuse, growth and failure eviction. This does not resolve the slow-frame risk. Check overlapping scheduler states and when submitted remaps complete before considering a default change. Preserve the existing upload for large frames and never wait for a mapped slot.

#### Render thread scheduling on Apple Silicon (G502)

**What stalls.** On an M4 with four performance and six efficiency cores the main thread reported QoS 33, the dedicated render thread and four compute workers 21 (Default). During some long mesh and command recording stages, macOS had runnable frame work waiting for CPU time. The scheduler moved threads across cores and preempted them for other runnable work, including the game's main thread and other processes. On Donington at tick 4176, 10.93 ms of the 15.03 ms before the encoder join was runnable or preempted on the render thread. At tick 4179 a 33.33 ms display interval included 9.61 ms in the mesh stage, 5.52 ms of that waiting for CPU. On Istanbul at tick 1608 the interval was 33.33 ms, render to commit 22.99 ms and runnable plus preempted time 7.53 ms.

**System Trace.** On `ff4ca88c`, attach Xcode 26.3 System Trace to the running process after the first view change with a 12 s rolling window and 81 s limit. After 12 s stop on a frame_stats worst render frame above 24 ms excluding acquire with a mesh, prepare, graph or submit stage above 5 ms. Align the thread-state export with frame markers by native thread ID and cross-correlating encoder jobs with running time. Check against independent per-thread CPU clocks. Mean absolute error on the last encoder job was 0.007–0.012 ms over 580–684 frames per capture. Subtract the drawable acquire interval from both elapsed time and thread states. Separate runnable plus preempted from blocked time, which includes synchronization with workers. Keep the four traced drives outside the timing comparison.

| Track and build | CPU over 18 ms, frames | Waiting for CPU, ms | Blocked, ms | Waiting for CPU on regular frames, ms |
| --- | ---: | ---: | ---: | ---: |
| Donington, original | 6 | 7.88 | 6.94 | 0.81 |
| Donington, tuned | 4 | 4.40 | 5.95 | 0.65 |
| Istanbul Park, original | 4 | 8.03 | 7.11 | 0.58 |
| Istanbul Park, tuned | 4 | 3.76 | 10.43 | 0.68 |

Regular frames have under 12 ms from render start to commit excluding acquire and under 20 ms between presentations. These short captures sample different hitches. On Istanbul at tick 4096 even the tuned render thread spent 5.74 ms blocked during meshes. At tick 4101 it spent 3.37 ms blocked in the join. Investigate the dependency that wakes the thread in those stages next. These samples do not explain every long interval.

**Change.** On arm64 macOS when the default compute count and `hw.perflevel0.physicalcpu` both equal four, use three compute threads and ask for User Initiated (25) on those workers and each dedicated render thread at startup. Only change Default QoS. Keep the main, async compiler and IO threads as they are. No affinity, real-time scheduling or busy waits. An unavailable topology query, preset split or explicit count keeps the original policy. In a developer build set `GRID_COMPUTE_THREADS=4` on this M4 to restore the control. The render thread startup hook avoids applying the change during extraction on the main thread.

**Comparison.** BMW 320si, 11 opponents, autopilot seed `0x5eed`, fullscreen Enhanced, Temporal 1512×945 to 3024×1890, 120 Hz, FIFO latency two, automatic pacing, F9, audio off. Original trace build `40038d61fffc`, then one local release build `3556f424b216` for all switchable trials. Screened 22 short drives including changing only render or worker QoS. Compared six pairs per track, alternating order across the series. In the first three rounds also tested two workers at User Initiated, in the last three also tested three at Default. All 36 long drives completed 5,400 ticks with matching terminal state per circuit, 15 view changes at 180 + 360k within one tick, 14 rear views at 360 + 360k for 60 ticks with returns within three ticks, no driving focus losses or reported bad or lost GPU samples. Two short launches with focus changes during startup were repeated.

Count drawable presentation intervals at ticks 100–5350. Camera windows cover ticks −7 through +62 relative to each action including returns. Average drive FPS from presented intervals and pool stage samples at ticks 500–5350. CPU is render start to main commit excluding acquire. Worker off-CPU is elapsed minus thread CPU for the last encoder job. Process counters average complete steady frame_stats windows.

| Original → tuned | Donington | Istanbul Park |
| --- | ---: | ---: |
| Mean presented FPS | 58.45 → 58.46 | 58.94 → 59.02 |
| Intervals over 16.67 ms | 4,436/29,459 → 4,583/29,490 | 4,058/29,587 → 4,439/29,610 |
| Over 29 ms | 50 → 39 | 33 → 26 |
| Over 29 ms near view changes | 16 → 9 | 4 → 4 |
| Over 29 ms near rear views and returns | 11 → 8 | 13 → 6 |
| Over 35 ms anywhere | 11 → 3 | 2 → 0 |
| CPU mean, ms | 7.921 → 7.828 | 8.185 → 7.908 |
| CPU over 18 ms, frames | 77 → 45 | 45 → 22 |
| CPU p99 near camera actions, ms | 13.82 → 12.64 | 12.96 → 11.64 |
| Worker off-CPU mean, ms | 0.042 → 0.028 | 0.042 → 0.028 |
| CPU load in cores | 2.117 → 2.052 | 2.110 → 2.013 |
| Involuntary switches per reporting window | 54,811 → 47,024 | 56,241 → 47,937 |

**Decision and limits.** CPU load, involuntary switches and mean worker off-CPU time fell in all twelve pairs. Two workers reduced switches further but raised mean CPU time on both circuits in the first block. Three at Default alone gave 25 and 16 intervals over 29 ms in the last block against 21 and 26 for the original and 28 and 16 for tuned. The combination targets CPU contention and severe hitches. The share missing 16.67 ms increased by 0.48 and 1.28 percentage points. Neither track holds 60 FPS.

Background load ranged from roughly 1.2 to 3.3 cores. Keep all runs. Excluding both Donington pairs with an arm above three external cores gives 13 → 7 intervals over 29 ms near camera actions. Removing the last Istanbul pair alone gives 7 → 9, so the rare-event result there is sensitive to one control. Repeat under controlled background load before generalizing.

**Image check.** Separate synchronized drives with one tick per frame and interpolation disabled matched drawn ticks, alpha and logged poses for 29 pairs per circuit. Median 8×8 luminance SSIM on output rows 400–1887 was 0.9902 and 0.9872. Inspected the lowest-scoring pairs (Donington tick 1620 and Istanbul tick 1441). No missing geometry was apparent. The captures differ slightly and do not establish parity for every frame.

**Clean release check.** Arm64 binary `90f9b5b654df`, two more pairs per circuit, original via `GRID_COMPUTE_THREADS=4` and tuned via defaults. Donington original/tuned then tuned/original, Istanbul the reverse. Use the same race and `GRID_CAMERA_PRESSES=3,1` for real-time changes and rear views. All eight reached 5,400 ticks with identical terminal state per circuit, all five views, 14–15 changes and 14–15 rear presses during the drive, zero driving focus losses and no invalid or lost GPU samples. Stop each process externally after the completion marker. The first run continued drawing the stationary scene until the harness timed out, the second did not exit on SIGTERM. Exclude everything after completion throughout.

From the driving frame_stats windows, skip the first six and last one (79 retained per run). Mean engine FPS on Donington was 57.98 → 58.71 and on Istanbul 58.50 → 59.26. Mean CPU load was 2.281 → 2.040 and 2.107 → 1.965 cores. Involuntary switches per window fell from 57,343 to 46,636 and 57,097 to 47,780. All four pairs moved in the same direction on those three measures. Highest reported frame time was 32.93 → 36.86 ms and 38.26 → 31.87 ms. These are engine counters with wall-clock input, separate from the tick-aligned presentation comparison.

#### Mesh and encoder waits on Apple Silicon (G503)

**Where the render thread waits.** Repeated G502 on `ac08afe7` with three compute workers, recording upload, collection and individual encoder jobs in a local release build (`2ed6e62cd433`). Xcode 26.3 System Trace, 12 s rolling window, 81 s limit. After the first view change and at least 12 s of recording, stop on a worst render frame above 17 ms excluding acquire with meshes or submit above 4 ms. Matched 722 Donington and 734 Istanbul Park frames by native thread and clock as in G502. The mean absolute difference between traced running time and the independent final encoder thread clock was 0.008 ms on each track.

- The render thread was blocked for 0.953 / 0.962 ms on average from render start through mesh specialization. Of that, 0.387 / 0.399 ms coincided with vertex upload and 0.328 / 0.335 ms with instance collection. Those jobs never overlapped in the control. Upload ran in PrepareAssets, which has to finish before PrepareMeshes.
- Of 0.363 / 0.326 ms blocked at the encoder join, 0.361 / 0.324 ms coincided with the last outstanding job. In the 17 / 15 joins longer than 2 ms, the last worker ran for 1.917 / 2.053 ms during the join. Only 0.033 / 0.023 ms elapsed between completion and resumption. At Donington tick 3310 the join took 2.42 ms including 1.90 ms blocked during the job. At Istanbul tick 984 the join took 2.10 ms including 1.65 ms blocked during the job. These samples point to unfinished work. Thread overlap alone cannot identify every wait.

**Changes on arm64 macOS.** Schedule coalesced uploads after mesh allocation and before CreateViews so collection can run concurrently. Skip a repeated removal when a hidden mesh has no GPU instance. Keep the first removal of a live instance, explicit Mesh3d removal and extraction on reappearance. Transform changes on invisible meshes previously generated about 1,610 / 1,614 removal requests per frame in short trials. The filter reduced that to about 8 / 10. For the primary packed Temporal view start finishing transparent commands while recording postprocessing, using the existing opaque overlap conditions, ordered pending list and queue submission. Developer overrides `GRID_MESH_UPLOAD_OVERLAP=0` and `GRID_TRANSPARENT_OVERLAP=0` independently restore the previous scheduling. Neither changes removal filtering.

**Experiment.** Screened 28 short drives including moving removal processing, asynchronous stream copies, finishing all view tails, and restricting upload to PrepareMeshes. The smaller change at the transparency boundary cut the mean join from 1.231 to 0.942 ms and 1.373 to 1.090 ms. In a separate release build with local switches and markers (`e5fc2497d603`) ran six blocks per track, 5,400 ticks per drive, varying order. Every block included control and all three changes. The first four also ran both scheduling changes without filtering. The last two also ran upload and filtering without early transparency finish. All 36 drives matched terminal state per track, with 15 changes of view, 14 rear views and returns within three ticks of their targets, no driving focus losses or invalid or lost GPU samples. System Trace and image captures were separate. Same M4, race settings, measurement windows and camera windows as G502.

| Control → combined | Donington | Istanbul Park |
| --- | ---: | ---: |
| Mean presented FPS | 58.78 → 58.70 | 59.14 → 59.20 |
| Intervals over 16.67 ms | 4,053/29,637 → 4,333/29,600 | 3,723/29,691 → 4,024/29,722 |
| Over 29 ms | 13 → 19 | 25 → 19 |
| Over 29 ms near view changes | 2 → 5 | 2 → 3 |
| Over 29 ms near rear views and returns | 4 → 8 | 14 → 2 |
| Over 35 ms anywhere | 0 → 0 | 0 → 0 |
| CPU mean, ms | 7.735 → 7.433 | 7.867 → 7.428 |
| CPU p99, ms | 11.570 → 11.295 | 11.371 → 11.087 |
| CPU p99 near camera actions, ms | 11.586 → 11.693 | 11.520 → 10.603 |
| CPU over 18 ms, frames | 9 → 24 | 25 → 11 |
| Mesh stage mean, ms | 1.473 → 1.326 | 1.469 → 1.247 |
| Mesh stage over 3 ms, frames | 311 → 154 | 213 → 89 |
| Encoder join mean, ms | 1.286 → 0.970 | 1.337 → 1.028 |
| Encoder join over 3 ms, frames | 52 → 29 | 87 → 40 |

**Limits.** Mean mesh, join and render CPU time excluding acquire fell in all twelve pairs. Some work moved earlier, increasing graph recording time by 0.151 / 0.116 ms. Presented FPS was essentially flat and the share above 16.67 ms rose by 0.96 / 1.00 percentage points. Keep all trials. In Donington block two the combined drive had about 2.99 cores of external load against 1.43 in the control and accounted for eight of the thirteen long intervals around camera actions. Removing that pair gives 6 → 5. The rare-event result is sensitive to background load. Neither track sustains 60 FPS. Investigate how earlier submissions interact with presentation targets before adjusting pacing. The fraction without an associated target rose from 11.71% to 15.62% and 11.21% to 16.89%. This association does not establish causality.

**Image check.** Matched 29 pairs per circuit on tick, interpolation alpha and logged pose with one tick per frame and interpolation disabled. Median 8×8 luminance SSIM on rows 400–1887 was 0.9881 / 0.9909. Inspected the lowest-scoring pairs (Donington tick 1620 and Istanbul tick 360). No missing geometry was apparent. Small differences remain and the sample does not cover every frame.

**Clean release check.** Arm64 binary `3085230fea31`, two more pairs per track. Filtering stayed on. Compare both scheduling overrides set to zero with defaults, reversing order in the second pair and starting with opposite orders across circuits. As in G502, use `GRID_CAMERA_PRESSES=3,1` and stop externally at the completion marker. All eight drives matched terminal state per track with all five views, 14–15 camera changes and 14–15 rear presses during driving, zero driving focus losses and no invalid or lost GPU samples. Keep 79 frame_stats windows per drive after removing the first six and last one.

| Scheduling off → on | Donington | Istanbul Park |
| --- | ---: | ---: |
| Engine FPS | 58.695 → 58.659 | 58.714 → 58.702 |
| Mean r_meshes, ms | 1.454 → 1.307 | 1.378 → 1.276 |
| Mean r_encode, ms | 2.710 → 2.832 | 2.761 → 2.895 |
| Mean r_submit, ms | 2.117 → 1.820 | 2.078 → 1.817 |
| Highest reported frame time, ms | 31.31 → 34.66 | 31.37 → 30.93 |

Mesh and submit time fell in all four pairs. These engine counters use wall-clock camera input. Keep them separate from the tick-aligned presentation results above.

#### Early Metal submissions and short display intervals (G504)

**Question.** Does earlier command submission after G503 disturb display timing on Donington? On the 120 Hz Mac, the focused Temporal FIFO path pairs presentations only while automatic pacing is at 60 Hz. At frame k it uses the displayed times of k−3 and k−2. If the computed target is at least 26 ms away, it presents without a time. This is a decision at presentation, after the main submit. A missing time can also mean plain vsync, missing history or a stale pair.

**Method.** Base `1b4abdab`, M4 on AC, macOS 15.7.7, Xcode 26.3, Rust 1.99.0, Bevy 0.19.1, wgpu 29.0.4. Separate the main commit, presentation request, end of presentation GPU work and actual Metal drawable `presentedTime`. Keep G503 settings and windows. Fullscreen BMW 320si with 11 opponents, muted autopilot, seed `0x5eed`, F9, Enhanced MetalFX Temporal 1512×945 to 3024×1890, FIFO depth two. Measure display intervals at ticks 100–5350 and per-drive FPS, lead and delay at 500–5350. A switch window runs from seven ticks before through 62 after. Combine the two overlapping windows for a look and return. A short drive ends at tick 2430 and uses the same margins.

**Screening.** 36 short drives across two temporary release binaries (`3c817841b124`, `02c9e1aea954`). Tested scheduling changes off, later main submission, later presentation, broader lead limits, earlier targets and rules tied to the previous intervals, alone and in combination. A blanket 27.5 ms lead limit reached 60.82 FPS on Donington but missed 16.67 ms on 23.25% of frames and frequently ran at plain vsync. Removing the positive correction after a 12.5 ms interval gave 55 and 26 intervals over 29 ms on Donington and Istanbul Park. Neither ships.

**Intervention.** All long drives used the second instrumented binary. A is unchanged. X disables both G503 scheduling changes with hidden mesh filtering still enabled. D requests a 450 µs sleep before the main submission. J requests the same sleep immediately before selecting the presentation target. Neither delay is in production. T keeps the original target when the observed interval at k−2 is within 0.7 ms of 12.5 ms and the target is 26 to under 29.5 ms ahead. It makes no other timing changes. No change to rendering commands, resolution, quality settings or the automatic pace selector.

**Does earlier submission matter?** Compare the first two blocks per track. Among frames with a computed lead, delaying the main submission reduced the share at or beyond the 26 ms cutoff on Donington from 10.82% to 6.71% and on Istanbul Park from 12.27% to 6.10%. Delaying only presentation reduced it to 7.05% and 8.98% respectively. The latter added about 0.54 and 0.58 ms between starting the presentation buffer and committing it. The later decision changes which frames keep a target. It does not consistently improve the whole drive.

| Variant | Donington FPS | Over 16.67 ms | Istanbul Park FPS | Over 16.67 ms |
| --- | ---: | ---: | ---: | ---: |
| A | 58.93 | 13.95% | 58.51 | 18.10% |
| X | 58.87 | 15.79% | 58.85 | 13.44% |
| D | 58.69 | 12.12% | 57.86 | 22.90% |
| J | 58.77 | 11.90% | 58.54 | 19.71% |

On Donington X, CPU to commit excluding acquire rose from 7.31 to 7.66 ms. Intervals over 29 ms around cameras rose from 3 to 14. On Istanbul Park X the same count fell from 8 to 3. Other processes averaged 3.59 CPU cores in the second Istanbul D drive. Only 68% of frames in the two Istanbul D drives had usable pair history compared with 88% in A. Retain all focused runs. These results do not isolate G503 scheduling as the cause of the rare stalls. Keep its overlap and avoid artificial CPU waits.

**Paired checks.** Donington ATDJX then XJDTA, Istanbul Park XJDTA then TAJDX. Two attempts on Istanbul Park lost focus and were replaced. All 20 completed drives kept focus and matched terminal state per track, with no reported invalid or lost GPU samples. Each ran 5,400 ticks with 15 view changes and 14 looks and returns within three ticks of their targets. Keep the unpaced parts in the table.

| A → T | Donington | Istanbul Park |
| --- | ---: | ---: |
| Measured intervals | 9,906 → 9,869 | 9,779 → 9,795 |
| Display FPS | 58.93 → 58.71 | 58.51 → 58.59 |
| Over 16.67 ms | 13.95% → 12.45% | 18.10% → 16.26% |
| Over 16.67 ms near camera actions | 14.36% → 12.27% | 19.01% → 16.47% |
| Mean absolute error from 1/60 s, ms | 1.450 → 1.212 | 1.786 → 1.585 |
| Repeated 12.5 / 20.83 ms pairs | 130 → 35 | 235 → 103 |
| Intervals over 29 ms (switch, look or return) | 3 → 10 (1 → 1, 2 → 5) | 17 → 13 (0 → 3, 8 → 3) |
| Presentation GPU end to display p99, ms | 11.74 → 11.56 | 11.18 → 11.07 |
| Acquire to display mean, ms | 31.92 → 31.94 | 32.75 → 32.62 |
| Acquire to display p95, ms | 37.25 → 37.89 | 40.85 → 40.63 |

Count overlapping four-interval sequences of short, long, short, long within 0.7 ms per interval. With the new lead window, T retained 189 targets on Donington and 247 on Istanbul Park. For sequences starting with 12.5 / 20.83 ms where the third frame had this lead, A repeated the pair in 126 of 202 and 122 of 228 cases. T repeated it in 0 of 145 and 0 of 181 cases respectively. The second interval is known only in retrospect. The code only uses completed callbacks. The share over budget fell in all four pairs, including when restricting each pair to ticks with valid history in both drives.

**Limits.** This improves cadence. It does not raise throughput consistently or establish a fix for the rare stalls. None of the 23 intervals over 29 ms in T had completed presentation GPU work by 16.67 ms. On Donington none of the ten were on a changed decision or the next two frames. Nine exceeded 13 ms on the CPU before the main submission excluding acquire. Five occurred between ticks 3535 and 3612 in the second drive, including three during a look. The 37.5 ms interval included 32.1 ms to commit, 15.9 ms of it in mesh preparation. Next capture worker scheduling and mesh preparation around this transition. Keep checking both camera tails and acquire-to-display latency.

**Clean release.** Arm64 `3fa4508506a9`, with no timing probes or experimental controls. Two 1,660-tick smoke drives with wall-clock camera presses every three seconds, including the cockpit and rear view. Both reached the scripted completion marker before external shutdown. No focus loss during driving or invalid GPU samples. These runs check playback, not display timestamps.

#### Rear-view stalls and render scheduling on Metal (G505)

**System Trace.** On the M4 with macOS 15.7.7 and Xcode 26.3, attached Instruments System Trace to a running Donington drive (local release `472ce6b92825`, base `3abe6d06`). Stopped on a long render before the encoder join near a rear view. Matched native thread IDs and render markers against thread states over ticks 504–1,163. The last encoder's running time differed from its thread CPU clock by 0.0043 ms on average over 611 frames. Discarded an earlier recording without thread states. Capture adds overhead. Other processes were using about three cores during the retained drive.

| Tick | Display interval | CPU to submit | Mesh phase | Running | Runnable or preempted | Blocked | Graph to join |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 729 | 33.33 | 20.4 | 11.63 | 0.91 | 8.77 | 1.95 | 3.72 |
| 731 | 25.00 | 21.5 | 10.96 | 1.27 | 5.76 | 3.91 | 4.66 |
| 774 | 25.00 | 18.9 | 2.32 | 0.91 | 0.24 | 1.16 | 9.61 |

All times in ms. CPU spans render start to main commit excluding drawable acquisition. Thread states refer to the render thread during the mesh phase. The first rear view in this table started at tick 720. At 729 the collector took 0.94 ms for 387 changes and the longest queue worker took 0.36 ms, overlapping the collector. Most of the delay was waiting to run. At 774 the graph itself used 6.27 ms of running time, with another 0.98 ms runnable or preempted and 2.30 ms blocked.

Near rear presses and releases (−7 through +122 ticks from press), compare 13 frames above 15 ms CPU against 140 below 12 ms CPU with display intervals below 20 ms. The mesh phase averaged 4.45 vs 1.68 ms, including 1.80 vs 0.13 ms waiting for CPU. Graph recording up to the join took 6.24 vs 2.18 ms, including 3.73 vs 1.52 ms running and 1.69 vs 0.55 ms blocked. The trace shows both scheduling delays and extra work. It cannot attribute every missed presentation to one worker or one GPU pass.

**Trials.** Kept the BMW race, 11 opponents, seed `0x5eed`, fullscreen Enhanced, Temporal 1512×945 to 3024×1890, FIFO latency 2, automatic pacing, F9 and muted audio. Camera changes start at tick 180 and recur every 360 ticks. Look back at tick 360 and every 360 ticks thereafter for 60 ticks. No system capture during timing. In 28 short drives, fresh mapped staging buffers, serial graph recording, higher render thread priority and narrower dirty ranges gave no consistent joint win. Smaller merge gaps cut high-percentile Donington upload volume at the cost of more copy commands.

Tested skipping empty retained instance queues (V) and polling for GPU timestamp callbacks at graph entry only if the next slot was busy (Q). V keeps removal-only work. Q can shift work to a later submission, so measure through the start of presentation recording too. Compared the combination against unchanged scheduling in three pairs per track (`cce44b95f77a`, 5,400 ticks). All 12 completed in focus with matching final state per circuit, 15 view changes, 14 rear views and returns, and zero invalid or lost GPU samples. Two unfocused attempts were excluded.

| Track | Mean FPS | CPU to submit, ms | Mesh, ms | Graph to join, ms | Intervals over 29 ms | Of those, near rear views |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Donington | 54.38 → 54.95 | 10.92 → 10.39 | 2.01 → 1.87 | 4.02 → 3.69 | 242 → 311 | 80 → 100 |
| Istanbul Park | 57.24 → 55.31 | 8.28 → 9.68 | 1.45 → 1.75 | 3.24 → 3.47 | 116 → 357 | 28 → 91 |

FPS averages per-drive presentation rates from ticks 500–5,350. Stage means pool those frames. Counts include ticks 100–5,350. Other processes averaged 3.55 vs 7.14 cores in the first Istanbul Park pair (sampled every five seconds). That one candidate run accounted for 308 of the 357 long intervals. Retain the whole series but avoid inferring a treatment effect from these pairs alone.

**Where the stalls occur.** In the Donington controls, 80/4,793 intervals near rear views exceeded 29 ms (1.67%), versus 162/8,915 elsewhere (1.82%). Of those 80, 43 took over 15 ms CPU to main commit, 24 had over 4 ms in mesh preparation or over 6 ms in graph recording, and 14 had finished presentation GPU work within 16.67 ms of the previous display. These groups can overlap. A stall during a rear view is real, but this series does not establish a higher rate during rear views. Separate late commits from frames ready on time but displayed late before changing submission policy.

**Isolated V trial.** In the short isolated comparison (`1ec57c1b0cb9`, 2,430 ticks, seven changes and six rear views per drive), mesh time went from 1.60 to 1.37 ms on Donington and 1.77 to 1.49 ms on Istanbul Park. Intervals above 29 ms went from 0 to 2 and 12 to 4. Other CPU load fell in both V drives, and the Donington control had no recorded presentation targets. Do not assign the whole difference to V.

Replayed the empty/nonempty masks from ticks 500–5,350 of the six long control drives. Five queues per frame. V eliminates 4,932 of 63,330 producer tasks on Donington and 7,719 of 66,635 on Istanbul Park, three sender clones per avoided task. A separate local Rust harness used three Bevy workers, a scope and three channels per frame, cloning the senders and passing them into each scheduled task without processing geometry. After warmup, ran 32 four-pass blocks alternating ABBA and BAAB. Median paired process CPU savings per frame were 0.15 and 0.33 **microseconds** (20/32 and 24/32 blocks), wall savings 0.07 and 0.13 microseconds. This isolates dispatch overhead only. The change removes redundant work but is too small to explain the long frames. Both culling paths still process changes and removals, including removal-only queues. No change to shading, geometry, camera timing or presentation policy.

**Recording decision.** Leave Q out. From main commit to starting presentation recording the mean rose from 0.83 to 1.25 ms and 0.67 to 1.16 ms with V+Q. The end-to-end benefit remains uncertain. Next, separate render-thread runnable time, dependency waits and actual encoding per pass in the same capture. Compare equivalent camera windows under matched CPU contention and check both commit and display tails before changing the graph schedule.

**Balanced follow-up.** Four more 3,960-tick drives per circuit in the diagnostic build `7818d36e6ac4` from the same pre-merge base. All eight finished in focus with matching terminal states per track, 11 changes of view, ten rear views and returns per drive within three ticks of their targets, no bad or lost GPU samples. Other processes averaged 1.33–1.72 cores. Compared A (control), V, Q and VQ inside each drive. Each condition saw the same eight switches and eight rear views across drives. For event index i from 4 through 19, change condition 30 ticks before tick 180i and score ticks −15 through +149. Index the sequence A,V,VQ,Q,Q,VQ,V,A by floor(i/2), adding three for even i, modulo eight. Flip the V and Q bits according to the four drive offsets. Verified the selected mode and producer count per scored frame.

| Track | Mode | Display FPS | Mesh, ms | Graph to join, ms | CPU through presentation recording start, ms (mean / p99) | Over 29 ms (rear / switch / all) |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| Donington | A | 58.97 | 1.273 | 2.529 | 7.72 / 10.98 | 4 / 1 / 9 |
| Donington | V | 58.86 | 1.255 | 2.661 | 7.84 / 11.95 | 3 / 2 / 8 |
| Donington | Q | 58.75 | 1.282 | 2.467 | 7.98 / 13.04 | 4 / 3 / 11 |
| Donington | VQ | 58.67 | 1.289 | 2.504 | 8.09 / 13.63 | 6 / 2 / 13 |
| Istanbul Park | A | 58.68 | 1.234 | 2.789 | 8.14 / 11.29 | 4 / 0 / 10 |
| Istanbul Park | V | 58.52 | 1.237 | 2.846 | 8.17 / 11.32 | 6 / 3 / 14 |
| Istanbul Park | Q | 58.60 | 1.274 | 2.638 | 8.38 / 12.68 | 2 / 1 / 7 |
| Istanbul Park | VQ | 58.60 | 1.257 | 2.633 | 8.39 / 12.77 | 1 / 2 / 6 |

FPS is 1,000 divided by the pooled mean display interval in ms. CPU excludes acquisition. Rear and switch counts use −7 through +122 and −7 through +62 ticks. Small differences in rare counts are inconclusive. **Withdraw V and keep Q out.** Neither alone nor together improved throughput or the CPU tail on both circuits. The dispatch saving does not justify a vendored change.

**Next trace.** Across all four modes the presentation GPU command buffer had finished by 16.67 ms after the preceding display in 14 of 17 long rear-view intervals on Donington and 11 of 13 on Istanbul Park. None of the 30 exceeded 4 ms in mesh preparation or 6 ms in graph recording. At Donington tick 772 the GPU finished at +5.94 ms, the requested target was +15.97 ms and the drawable was presented at +50.00 ms. At tick 2,262 the same target and display interval followed GPU completion at +12.45 ms. Under light contention investigate presentation first. Align drawable ID, target, GPU completion and actual presentation with compositor and display events. The gap alone cannot identify the component that delayed presentation. Keep the high-contention CPU case separate.

#### Metal drawable deadlines and direct display (G506)

**Reproduce.** Base `6f170aeb`, M4 on AC, macOS 15.7.7, Xcode 26.3, Rust 1.99.0, Bevy 0.19.1, wgpu 29.0.4. Use the G504 drive, camera windows and margins. BMW 320si with eleven opponents, muted fullscreen autopilot, seed `0x5eed`, F9, Enhanced MetalFX Temporal 1512×945 to 3024×1890, 120 Hz ProMotion, FIFO latency two, automatic pacing. Change view at 180 + 360n ticks, look back for 60 ticks at 360 + 360n. Record the Metal drawable ID, requested time, GPU end of the presentation buffer and drawable `presentedTime`. The latter measures display intervals. A completed command buffer alone does not establish that the panel could show the frame.

**System traces.** After the first view change attach `xcrun xctrace record --template "Metal System Trace" --attach PID --time-limit 5s`. A 17-second attempt timed out saving and is excluded. Export `time-info`, Core Animation client requests and presented handlers, display surface queue, swaps, displayed surfaces, compositor events and VSync intervals. Convert the trace origin from Mach absolute ticks with its reported timebase (125/3 ns). Match `presentedTime` to the actual swap and built-in display VSync within 1 µs. Exclude 80 ms at either boundary and deduplicate VSync by using the built-in panel lane. Link queue entries by swap ID, callbacks by drawable ID. Use the displayed surface's direct flag to distinguish direct presentation from a compositor pass.

All 310 interior samples per track went directly to the display. The compositor interval tables were empty. Callback delays at p99 were 0.43 ms on Donington and 0.41 ms on Istanbul Park. This capture gives no evidence of an expensive compositing pass. The traces covered different pacing states. Donington had 301 timed requests while Istanbul Park had switched to plain FIFO. Do not compare their rates as a track effect.

| Traced window | Above 16.68 ms | Presentation GPU done by 16.67 ms | No VSync by budget | Last eligible VSync before GPU end | GPU lead at most 2 ms before VSync |
| --- | ---: | ---: | ---: | ---: | ---: |
| Donington | 23 | 19 | 4 | 7 | 8 |
| Istanbul Park | 98 | 72 | 0 | 41 | 31 |

The last three columns partition the GPU-ready misses. These are observed VSync timestamps, not the driver's internal latch deadlines. On Donington nine of the 19 had a requested time beyond budget. At tick 647 drawable 660 had no deadline and lasted 8.33 ms. The two-frame clock then requested drawable 661 at +24.30 ms. Its presentation GPU buffer finished at +12.48 ms, it entered the surface queue at +17.52 ms and appeared at +25.00 ms. At tick 409 the target was +15.97 ms and the GPU finished at +16.46 ms, only 0.20 ms before VSync. The display advanced at +25.00 ms. No interval above 29 ms with an early GPU finish occurred inside these two short windows. The G505 50 ms outliers remain unattributed.

**Controls without Instruments.** One temporary release binary `4e1cd95347d6`. A is unchanged. M asks Metal for a 15.967 ms minimum duration instead of an absolute time whenever paired pacing is active. B uses this only when paired pacing has no valid target. E and J move accepted targets 1 ms earlier and 0.55 ms later respectively. Keep the original eligibility and lead limits. No change to rendering or quality. Measure intervals from tick 100 through the end minus 50 ticks, FPS and GPU-end-to-display delay from tick 500. Include automatic fallback to plain FIFO. Mean absolute error is relative to 1000/60 ms.

| 2,430 ticks | FPS | Above 16.67 ms | Mean absolute error, ms | GPU end to display p99, ms | Above 29 ms |
| --- | ---: | ---: | ---: | ---: | ---: |
| Donington A | 58.27 | 13.43% | 1.23 | 11.38 | 1 |
| Donington M | 58.01 | 21.86% | 2.25 | 9.47 | 3 |
| Donington E | 58.40 | 22.79% | 2.23 | 13.29 | 6 |
| Donington J | 59.01 | 9.38% | 0.91 | 10.84 | 0 |
| Donington B | 58.83 | 8.57% | 0.82 | 15.83 | 0 |
| Istanbul Park A | 58.77 | 16.15% | 1.47 | 11.34 | 3 |
| Istanbul Park M | 59.21 | 20.79% | 2.08 | 9.49 | 1 |
| Istanbul Park E | 59.24 | 30.05% | 2.55 | 13.49 | 0 |
| Istanbul Park J | 58.65 | 15.03% | 1.45 | 10.91 | 2 |
| Istanbul Park B | 59.77 | 22.79% | 2.36 | 12.64 | 1 |

The first ten drives ran A M E on Donington, E M A B J on Istanbul Park and J B on Donington. Repeat the best screen (J) in reverse order with 3,510 ticks. Donington A → J was 58.97 → 59.16 FPS, 10.22 → 10.85% over budget and 0 → 3 intervals above 29 ms. Istanbul Park was 58.81 → 59.04 FPS, 13.77 → 22.21% and 0 → 2. Istanbul J spent part of this drive at plain FIFO. All 14 controls finished focused, no bad or lost GPU samples, matching terminal state per circuit and length. Seven switches and six looks and returns per short drive, ten and nine per longer drive, within one tick. Other processes averaged 1.14–1.79 CPU cores per drive. Reject all four broad changes. Even the shorter GPU-to-display delay in M came with less regular frames.

**Target the recovery.** The four A drives contain 621 intervals above 16.68 ms with a GPU finish by 16.67 ms and a requested time beyond 16.68 ms. In 384 the most recent interval available to the pair algorithm (k−2) was 25 ms. In 532 the actual preceding interval (k−1) was 12.5 ms. These counts overlap. A CPU check of k−1 at submission generally cannot see its timestamp yet. For example, in the first Donington A drive only two of 115 such requests already had that callback. Avoid waiting for it.

**Matched recovery experiment.** Temporary binary `1c6c5e68ca72`. Test L, R and LR against A inside each drive. L changes the correction for a 25 ms observation from −2 ms to −4.167 ms, retaining the G497 exception after 8.33 / 25 ms. With a 12.5 ms catch-up this requests the next presentation at +15.97 instead of +18.13 ms. R drops the positive correction on observing 25 / 12.5 ms. LR combines them.

Eight focused drives of 3,780 ticks. Each had 11 view changes (the last at the endpoint), ten rear views and returns within one tick, matching final states per track and no invalid or lost GPU samples. Other processes averaged 1.14–1.52 cores. As in G505, switch arms at tick 180i−30 and measure from 180i−15 through 180i+149 inclusive for i = 4…19. Use the sequence 0,1,3,2,2,3,1,0 indexed by floor(i/2) plus three for even i, modulo eight. XOR with offsets 0,1,2,3 for the four drives of each track (bit 0 for L, bit 1 for R). Verified the selected arm per drawable. Each arm saw the same eight switches and eight rear views. Count adjacent changes only within each window. Recovery counts require a timed third frame following 25 / 12.5 ms within 0.2 ms of each duration. Count its miss above 16.68 ms.

| Track | Arm | FPS | Above 16.67 ms | Mean absolute error, ms | Recovery misses | Above 29 ms |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| Donington | A | 59.10 | 14.17% | 1.351 | 62/68 | 3 |
| Donington | L | 58.99 | 14.34% | 1.289 | 11/52 | 1 |
| Donington | R | 59.12 | 14.78% | 1.443 | 64/68 | 2 |
| Donington | LR | 58.89 | 11.94% | 1.265 | 19/100 | 0 |
| Istanbul Park | A | 58.81 | 16.91% | 1.590 | 59/71 | 0 |
| Istanbul Park | L | 58.72 | 15.18% | 1.455 | 15/82 | 1 |
| Istanbul Park | R | 58.53 | 16.93% | 1.635 | 73/86 | 4 |
| Istanbul Park | LR | 58.81 | 14.73% | 1.586 | 12/104 | 1 |

**Keep L only.** Adjacent interval changes over 8 ms fell from 590/2,483 to 501/2,474 and from 634/2,468 to 578/2,461. Mean absolute change fell from 2.64 to 2.52 ms and 3.12 to 2.90 ms. Display p95 stayed at 20.83 ms on Donington and 25 ms on Istanbul Park. Both p99s stayed at 25 ms. LR cut the count of late targets but raised the number of 25 ms frames from 121 to 174 and 155 to 206, with Donington p95 rising to 25 ms. R alone failed to address the recovery.

In the G504 rear-view windows A → L over-budget shares were 14.07 → 12.88% and 17.07 → 13.93%. Around view changes they were 15.15 → 16.70% and 16.92 → 16.92%. L had one 29.17 ms interval during a Donington look and one on an Istanbul switch. In both, the presentation GPU buffer finished after 21 ms. GPU-end-to-display p99 increased from 10.80 to 11.91 ms and 10.70 to 11.27 ms. This is a targeted recovery improvement with a trade-off in that wait. It does not raise mean FPS or eliminate all slow frames.

Automatic pacing switched to plain FIFO during parts of three drives. Restricting the comparison to windows entirely paced at 60 Hz in all four drives (five ticks of margin) leaves eight windows on Donington and ten on Istanbul Park. Recovery misses still fall from 31/32 to 9/39 and 51/61 to 15/73. Mean absolute error in this subset rises from 0.91 to 1.07 ms and 1.36 to 1.47 ms. Only the specific recovery effect is consistent. Next isolate first misses with under 2 ms of GPU lead and use a rolling trace triggered on a long interval with ample lead. Avoid attributing it to the compositor without matching the actual swap.

#### Scheduling early Metal frames in Game Mode (G507)

**Setup.** Base `eb24d753`, M4 on AC, macOS 15.7.7, Xcode 26.3, Rust 1.99.0, Bevy 0.19.1, wgpu 29.0.4. Use the G506 muted BMW race with 11 rivals, F9, seed `0x5eed`, fullscreen Enhanced, Temporal 1512×945 → 3024×1890, ProMotion 120 Hz, FIFO latency two and automatic pacing. Change camera at 180 + 360n ticks and hold look-back from 360 + 360n through the next 60 ticks. Use actual Metal drawable presentation intervals at ticks 100 through N−50 inclusive, including the grid start. For comparison with earlier work calculate steady FPS and latency from tick 500. Use G504 event windows.

**Launch matters.** A release executable run directly from Cargo's output directory lacks the package's game category. For Game Mode tests use the macOS package metadata from `tools/build_macos.py`. The local harness put a hard link to the same executable in a temporary Contents/MacOS directory with a distinct bundle ID and the game category and keys. Pass the original game root separately. Check the game process, category and enable/disable events in `gamepolicyd`. Do not attribute a change in launch conditions to renderer work. No system settings or installed game files need changing.

**Diagnosis.** With automatic pacing off, 2,160 ticks on Donington / Istanbul Park gave 60.79 / 60.15 steady FPS but 30.14% / 31.08% of all displayed intervals exceeded 20 ms. With FIFO retained, removing CPU sleeps, extending the lead alone with forced pairing, using a constant pair period and calling present from a scheduled handler did not beat the Donington control in initial screening. Those trials ran outside a game bundle.

For a separate five-second Metal System Trace on Donington, attach after tick 1130. Export `metal-gpu-intervals` and `time-info`, use the G506 time conversion, group the game's active intervals by frame, require UI and match the last GPU interval end to the nearest presentation-buffer GPU end within 1 ms. Over 286 matches at ticks 1378–1712 the GPU finished on average 16.95 ms after the preceding display on the 110 slow intervals versus 11.87 ms on the others. Mean active spans included 5.15 ms for MetalFX, 2.26 ms for ambient occlusion including preparation and denoising, 1.87 ms for Type2 and 0.70 ms for the OSD overlay. They overlap. Measure each separately. Instruments warned of backdated signposts. Only active GPU intervals were used and this drive is excluded from all timing comparisons.

**Changes.** A is the existing G506 path. T keeps the 60 Hz target when a fast frame submits more than 26 ms early. Limit the lead to 34 ms and keep the recent-history and stall guards. If k−1 is already visible, target one period after it. Otherwise keep a full pair after a 12.5 ms interval and allow up to a quarter period of recovery after 20.83 or 25 ms. Preserve small jitter feedback and the one/three-refresh case. Keep CPU pacing, the two-frame FIFO and the focused 120 Hz Temporal gate. For example, 2,581 and 3,662 timed requests in the first long combined runs had more than 26 ms lead. Losing a target can cause a short frame followed by a late one even when the GPU finishes early.

O marks the OSD's temporary 4× MSAA attachment transient and discards it at resolve on Apple silicon. The overlay still stores its single-sample sRGB texture, including empty clears. S keeps the SSAO edge write, then writes full visibility and skips the 18-sample horizon search at reversed depth zero. Limit this to jittered single-sample views on Apple silicon. All occupied pixels retain the original kernel. The underlying scene resolution, postprocessing, visible sky, HUD samples and rival count are unchanged.

**Screening.** In two 2,430-tick Game Mode drives per variant, one per circuit, OS alone had 4.98% / 5.17% above 20 ms, OST had 1.51% / 1.05%. Also deferring raw sky generation during reuse gave 1.23% / 2.11%. Exclude the sky change. In separate short runs without Game Mode the O change alone was mixed. The combined result does not establish a standalone FPS gain for each shader or attachment change.

**Long control.** One instrumented binary `b353deb47d27`. Run 5,400 ticks per drive. Order Donington A, OST, Istanbul OST, A, T, Donington T. Each finished focused, with 15 changes of view, 14 rear views and returns, identical final simulation state per circuit and no invalid or missing GPU timing samples. No capture or build during measurements. Background load averaged 1.00–1.43 cores per drive. Replay the timed requests against the shipping calculation, resetting history when the swapchain restarts. All 10,029 OST targets agree within 4 ns. Neither initial long OST run exercised the special one/three-refresh branch. It retains its dedicated test.

| Circuit | Variant | Steady FPS | Display p95 / p99 ms | >20 ms | >20 ms on switches | >20 ms on rear views | GPU span ms | Acquire to display mean / p99 ms |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Donington | A | 59.74 | 20.83 / 25.00 | 7.67% | 9.50% | 7.14% | 16.10 | 29.84 / 37.25 |
| Donington | T | 59.88 | 16.67 / 20.83 | 1.53% | 2.19% | 1.98% | 15.75 | 32.86 / 37.14 |
| Donington | OST | 59.96 | 16.67 / 16.67 | 0.46% | 0.60% | 0.57% | 15.21 | 32.34 / 33.11 |
| Istanbul Park | A | 59.85 | 20.83 / 25.00 | 7.25% | 6.38% | 7.72% | 15.98 | 29.38 / 37.30 |
| Istanbul Park | T | 59.90 | 16.67 / 20.83 | 1.41% | 0.80% | 1.93% | 15.87 | 32.85 / 36.74 |
| Istanbul Park | OST | 59.98 | 16.67 / 16.67 | 0.36% | 0.20% | 0.45% | 15.26 | 32.97 / 33.10 |

**Trade-off.** Earlier GPU completion and retaining presentation targets increase mean GPU-end-to-display time from 7.69 to 11.61 ms on Donington and 7.56 to 12.40 ms on Istanbul Park. The mean acquisition-to-display interval also grows, while its p99 improves. This does not measure input-to-photon latency. A frame can still take 25 ms. Averages near the cap do not establish perfect pacing on other systems or with background load.

**Reverse-order repeat.** Repeat OST on Istanbul Park and then Donington for 5,400 ticks each. All 15 switches and 14 rear views per drive, same final states, no focus losses, no bad or lost GPU samples. The system log contains matching Game Mode enable and disable records for all 22 launches from the temporary package, including image checks.

| Track | Repeat p95 / p99 ms | >20 ms, first → repeat | Pooled steady FPS | Pooled p95 / p99 ms | Pooled >20 ms | Switches >20 ms | Rear views >20 ms |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Donington | 16.67 / 16.67 | 23/5039 → 50/5037 | 59.95 | 16.67 / 16.67 | 0.72% | 0.74% | 1.10% |
| Istanbul Park | 16.67 / 20.83 | 18/5038 → 229/5034 | 59.97 | 16.67 / 20.83 | 2.45% | 1.44% | 2.60% |

Pool the intervals, never the percentiles. Both p95 values stayed below 20 ms in both long runs. Istanbul p99 did not. Of 229 slow intervals on the repeat, 162 followed 20.83 / 12.5 ms, 190 had a GPU completion by 14.67 ms and only three had a requested time beyond 16.68 ms. These counts overlap. Investigate panel cadence during these clusters before moving requests earlier again. Replaying all four long OST drives matched all 20,056 timed requests within 4 ns. The untimed fallback remains available.

**Image check.** Separate 2,020-tick A and OST drives on both circuits with F9 off, `GRID_TICK_INTERPOLATION=0 GRID_MAX_TICKS_PER_FRAME=1 GRID_WINDOW_SHOT_TICKS=172,228,389,468,638,750,971,1140,1263,1350,1470,1530,1625,1695,1835,1965`. Every shot landed on its requested tick at alpha 1.0. Same camera switches and final simulation state per circuit. Exclude these drives from timing. Median non-overlapping 8×8 luminance SSIM over complete blocks was 0.9931 / 0.9935. Median absolute luma error averaged over pixels was 0.45 / 0.50 levels on a 0–255 scale. The largest mean brightness difference was 2.05 levels at Istanbul tick 1625, five ticks after leaving the cockpit, falling to 0.009 at 1695. No obvious missing overlay or edge change in inspected views. These samples do not establish pixel identity or rule out transient changes elsewhere.

#### Bounding consecutive Metal presentation requests (G508)

**Question.** Can we keep p99 of actual display intervals below 20 ms on both circuits? G507 showed that a run near 60 FPS could still contain long sequences of alternating 20.83 and 12.5 ms intervals. On the slow Istanbul Park repeat the GPU had often finished in time. When the latest callback is two frames old, independent estimates for even and odd drawables can carry different phases.

**Change.** Under the existing macOS cadence gate, use the actual preceding presentation whenever available. Otherwise, with a valid pair of callbacks, advance the previous request by 1/60 s and bound it to within 1/240 s of the two-period target derived from the display. This allows correction in either direction and limits the lead to 36.8 ms with the existing 0.7 ms margin. Use G507 to start a sequence. An untimed request clears it. Missing, stale or out-of-order display history still prevents extrapolation. This changes presentation scheduling only. No changes to rendering, input, CPU sleeps or queue depth.

**Protocol.** Base `d4b1949b`, same M4, software, fullscreen Game Mode setup, BMW, 11 rivals, seed, Temporal resolution, scripted camera cycle and timing windows as G507. One instrumented binary `9db79dd390df`. Record the Metal drawable presented times locally. Exclude builds and captures during drives. Compare the original scheduler A to bounded requests G. K allows advances only. Y and L reset to the display pair when the prediction differs by at least 8.5 and 4.4 ms respectively. For 2,430 ticks on Istanbul Park, A / G / a fixed 4.17 ms delay after a 20.83 then 12.5 ms pair / K produced 0.59% / 0.32% / 2.97% / 0.78% over 20 ms.

Run 5,400 ticks per drive, in order IG, IA, IK, DK, DA, DG, DG, IG, IY, DY, DL, IL (I for Istanbul Park and D for Donington). Each long drive includes 15 changes of view and 14 rear views with returns. Pool intervals across repeats before computing percentiles. Use ticks 100 through 5,350 for intervals, including the grid start, and start the steady averages at tick 500.

| Track | Variant | Steady FPS | Display p95 / p99 ms | >20 ms | Switches >20 ms | Rear views >20 ms | Acquire to display mean / p99 ms |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Donington | A | 59.90 | 16.67 / 16.67 | 49/5035 (0.97%) | 1.79% | 0.79% | 32.56 / 35.73 |
| Donington | G pooled | 59.95 | 16.67 / 16.67 | 87/10075 (0.86%) | 0.69% | 0.73% | 32.20 / 33.11 |
| Istanbul Park | A | 59.95 | 16.67 / 16.67 | 37/5034 (0.74%) | 0.20% | 1.02% | 32.66 / 33.10 |
| Istanbul Park | G pooled | 59.96 | 16.67 / 16.67 | 69/10069 (0.69%) | 0.25% | 0.79% | 32.28 / 33.10 |

**Limits.** Both fresh controls also met the p99 goal. The historical 20.83 ms Istanbul Park p99 in G507 includes an outlier run from a separate series. The small differences here do not establish an FPS improvement or elimination of alternating intervals. G met the display target in each run, with 44/5038 and 43/5037 slow intervals on Donington and 35/5034 and 34/5035 on Istanbul Park. All four peaked at 25 ms. Pooled switch and rear-view p99 was 16.67 ms on each circuit. The first Donington run near camera switches had 11/1007 slow intervals and interpolated p99 of 20.58 ms, and the repeat had 3/1008. The Istanbul Park switch rate went up slightly. Acquire-to-display latency does not measure input latency.

**Sensitivity to the start.** The 94 untimed G frames in these windows all occurred by tick 125 and remain in the display results. Starting instead at tick 500 gives the same 16.67 ms p99 in all six A and G runs. The share above 20 ms then changes from 39/4649 to 68/9306 on Donington and from 19/4653 to 43/9308 on Istanbul Park. The small Istanbul Park advantage in the full window reverses in steady driving.

**Alternatives.** On Donington / Istanbul Park, K hit 1.19% / 2.05% over 20 ms, Y hit 4.89% / 2.50% and L hit 8.84% / 3.56%. The last two variants showed why the fallback matters. With L on Donington, 423 of 445 slow intervals had a requested time later than 16.68 ms after the preceding display. With G that happened on nine of 87. G still had 29 slow intervals following a 20.83 / 12.5 ms pair on Donington and seven on Istanbul Park. Check longer sessions for clusters before tightening the bounds further.

**Checks.** All 16 drives finished focused with matching Game Mode process and enable/disable records, no invalid GPU timings and no gaps in the measured drawable sequence. The final pose matched across long drives per track. Background load averaged 1.08–1.42 cores per long drive. Replayed all 20,050 timed requests in the four long G windows against the final scheduler with a maximum difference of 1 ns. Twelve cadence tests cover the prediction bounds, callback priority, discontinuities, bootstrap and recovery. No diagnostic switches or traces ship.

#### Platform checklist for PR 126

**High priority, row 635.** Continue [row 515](#windows-and-android-follow-up-for-row-515) for the earlier work in [#118](https://github.com/PipeKnight/drig-race-driver/pull/118). This list covers [#126](https://github.com/PipeKnight/drig-race-driver/pull/126). The timings in G479–G508 are Mac observations. A shared implementation still needs a native measurement wherever the feature is active.

1. **Establish which paths run.** Record adapter, API, preset, active passes, upscaler, samples, refresh, queue depth and thermal state. Compare DX12 and Vulkan on Windows, Vulkan on Linux including an integrated GPU or Steam Deck, and sustained Android Vulkan on Adreno and Mali. On desktop check native resolution and the available temporal upscaler. Test Android at its actual device profile. Skip inactive work and record why. Start with the shared changes in G479 and G482–G484. Check the authored windscreen lighting bypass with coverage masks, reuse of opponent part placement, car-clock chase blends, first-visible cover bounds, skipped leading stock projections and reused rectangle storage. Exercise cuts, rear-view returns, damage and disappearing covers.
2. **Reduce GPU work first on GPU-limited devices.** Test the G496 shared lighting timeline per mapped material slab against per-material binding (row 512). Log groups, texture indexing support, the base material, fragment storage and sampler limits. Check adjacent slabs, independent timelines and unloading. With F1755 enabled compare ordinary updates with G482/G494 staged diffuse and specular work in face pairs. Retain the drift limit, full kernel, coherent publication and invalidation on a cut or binding change. Verify all six faces by readback. Test tree shadow streaming after final cascade culling, including unseen casters returning after a sun turn. Warm the walking spectator prepass, main and mirror variants before the start and check cold and warm caches separately.
3. **Avoid copies and discarded shading.** Test G488 direct sampling of main depth and direct glass output into the transmission target separately. Confirm texture usage, attachment hazards and the two-sample fallback. Gate G489 on complete authored rail replacement and compare partial blends. For G507 measure transient HUD multisample attachments discarded after resolve and skipping empty-depth SSAO work. Check alpha, edges, reverse depth, motion and tile bandwidth. Keep stored results where another pass reads them.
4. **Reduce CPU preparation and transfer cost.** For G491/G497/G498 compare dirty mesh pages, smaller instance ranges, bounded fragmented writes and grouped indirect uploads with whole uploads. Measure bytes, command count and CPU time on discrete and shared memory. Validate reallocation, empty lists and unchanged neighbours by readback. Try G492 single-bin zero offset reuse and G495 CPU mirror work items against GPU unpacking. Check G498/G503 empty jobs and hidden instance removal on rapid visibility changes. Exercise cockpit entry, resize, a second race and device recreation.
5. **Schedule work for the local hardware.** Compare serial fixed, frame and extraction schedules separately (G479/G481/G493), preserving deferred commands and window-thread requirements. Profile runnable time and preemption before changing pool size or priority (G502). Revisit command boundaries before cockpit transparency, tracker recycling and command buffer reuse (G480/G485). Test prepass, opaque and transparent encoding overlap, then mesh uploads alongside instance collection (G490/G497/G503). Preserve resource barriers, discard fixups and submission order. Compare CPU saved with GPU bubbles. The M4 worker count, Apple QoS classes and MetalFX hooks are platform specific.
6. **Measure actual display cadence.** Use DXGI presentation statistics or PresentMon, Vulkan presentation timing where supported, and Android FrameTimeline or equivalent. Correlate submission, GPU completion and display as in G486/G499–G501/G505–G506. Investigate native feedback for G487/G492/G497/G504/G507–G508 only where a comparable FIFO or half-refresh target exists. Test fixed refresh, VRR, caps, lost focus and recovery. Reject longer queues that mask stalls by increasing input latency. Keep rejected phase corrections and empty queue trials out of defaults.

**Acceptance.** Use Donington, Istanbul Park, Washington DC, night Shibuya and the full Le Mans 24 cycle, muted with opponents, timed switches and rear views. Run variants individually and combined in both orders with at least two pairs. Compare CPU work, GPU spans, display FPS, p95, p99, fraction above 20 ms, worst camera windows, latency, memory and thermal cost. Use the platform budget as well on 30 Hz devices. Count reproducible CPU, GPU or tail savings even with a capped mean. Require matched simulation and fixed-tick image checks including motion, transitions, dawn and cockpit mirrors. Keep current defaults on untested adapters.

#### Le Mans lighting, walking spectators and the Metal display clock (G510)

**Question.** What changes the cost of a race with a moving sun, and what explains the first long frames in night Shibuya? Test the two reference circuits and Washington DC as well. A mean near 60 can hide poor pacing.

**Setup.** The paired tests use `11e0a4aa` with `1b4628f7` from main. The final checks include `ecf090ce` from main. M4 on AC, macOS 15.7.7, Xcode 26.3, Rust 1.99.0, Bevy 0.19.1, wgpu 29.0.4. Use the G507 fullscreen Game Mode setup, sound off, Enhanced MetalFX Temporal 1512×945 → 3024×1890, F9, FIFO latency two, automatic pacing on a 120 Hz ProMotion display. Use the local game root, separate data directories, `GRID_AUTOPILOT=1`, `GRID_AI_SEED=0x5eed` and the G507 drawable timestamp and input probes. Drive a BMW 320si with eleven opponents for 12,960 ticks using race.ini, race-istanbul.ini, race-shibuya.ini (six laps), or race.ini with tracks/usa/washington/route_0. For Le Mans use le-mans-24.ini, DBR9, 15 opponents, `GRID_SERIES_SEED=2775650309`, 45,000 ticks with the stock 720 s limit. The accelerated stress test separately overrides time_limit to 208 s and uses 12,960 ticks and series seed 2777278449. These scripts stop near the end of the daily cycle, before the next 15:00. The series seed controls the grid separately from the AI seed. Earlier Le Mans screens with different grids cannot establish pixel equivalence.

**Pairs.** A keeps the original scan, mesh replacement, pipeline timing and pacing. C skips the idle scan, streams changed tree casters on Apple silicon and warms the walking crowd. B also keeps the existing 60 Hz presentation clock through short stretches of marginal load. On the four shorter tracks each listed configuration has two runs in opposite order. Each Le Mans cell is one run. Capture the difference between consecutive valid Metal drawable presentation times, discard the first 100 and last 50 ticks and pool intervals before computing percentiles and FPS. Exclude runs with lost focus. Change camera at tick 180 and every 360 ticks thereafter. Hold rear view for 60 ticks starting at tick 360 and repeat every 360. There are 36 switches and 35 rear views, or 125 and 124 at stock Le Mans speed.

| Route | Mode | Display FPS | p95 ms | p99 ms | Above 20 ms % | Max ms |
|---|---|---:|---:|---:|---:|---:|
| Le Mans 720 s | A | 59.60 | 25.00 | 25.00 | 17.09 | 33.33 |
| Le Mans 720 s | C | 59.38 | 20.83 | 25.00 | 23.55 | 33.33 |
| Le Mans 720 s | B | 58.97 | 25.00 | 25.00 | 12.66 | 37.50 |
| Le Mans 208 s | A | 52.05 | 25.00 | 116.71 | 17.64 | 154.17 |
| Le Mans 208 s | C | 57.21 | 25.00 | 29.17 | 21.19 | 41.67 |
| Washington | A | 58.25 | 25.00 | 25.00 | 17.72 | 29.17 |
| Washington | C | 58.22 | 25.00 | 25.00 | 16.60 | 29.17 |
| Washington | B | 57.97 | 25.00 | 25.00 | 14.29 | 29.17 |
| Shibuya | A | 59.98 | 16.67 | 16.67 | 0.42 | 33.33 |
| Shibuya | C | 60.00 | 16.67 | 16.67 | 0.22 | 25.00 |
| Donington | A | 59.97 | 16.67 | 16.67 | 0.65 | 29.17 |
| Donington | C | 59.98 | 16.67 | 16.67 | 0.44 | 25.00 |
| Istanbul Park | A | 59.95 | 16.67 | 16.67 | 0.52 | 25.00 |
| Istanbul Park | C | 59.94 | 16.67 | 16.67 | 0.53 | 25.00 |

**Le Mans.** The sun direction test compares adjacent frames. At the stock rate it never triggered a mass rebuild in the measured interval. The median time in `shadow_twins` fell from 111.88 to 4.67 µs by skipping stationary placements while still accepting late meshes. In the accelerated control, 232 turns replaced 5,332 meshes each and 232 display intervals exceeded 90 ms. C streamed 35,306 updates over 295 turns after visibility, at most 225 per frame, with zero intervals above 90 ms. Rebuild a pending caster on first visibility with the current basis. The percentage above 20 ms went up in that stress test. Opt out with `GRID_METAL_TREE_SHADOW_STREAM=0`. Keep the light drift bounds from F1755. The large lighting improvement over pre-F1755 builds cannot be credited again to this PR.

**Shibuya.** Three walking spectator pipeline requests during play moved to warmup. Register an idle specimen only when the initial scene has no live walker. The earlier 383 and 312 ms outliers did not recur with warm caches, so these runs cannot quantify cold compilation. The paired image check with one tick per frame covered 14 Le Mans frames and six Shibuya frames. Maximum full-frame mean absolute error was 0.41 and 0.18 RGB8 levels respectively. These pairs precede the separate contact correction below.

**Display clock.** Keep an existing 120/2 schedule only with focused Apple silicon Temporal, automatic pacing, FIFO and no cap, mean below 20 ms and work p90 below 15 ms. A to B mean absolute interval error from 16.67 ms fell from 1.884 to 1.304 ms on Le Mans and 1.642 to 1.154 ms on Washington. This trades a small mean FPS loss for more regular delivery. Le Mans intervals above 29 ms rose from 176 to 199. Use `GRID_METAL_HOLD_PAIR=0` for the previous clock. Rejected earlier proactive drift correction, shadow scissoring and forcing a faster software clock. They worsened p95, GPU time or p99 in their control runs.

**Five-track check with the road fix.** Measured on `a331e1c2` plus these changes with local instrumentation (executable SHA-256 prefix `baeb79cff379`). One focused run per row. The subsequent release merge `dff5a2ba` already contains PR 126. These are measurements from before that merge. They do not isolate the cost of the restored lighting. The camera and rear columns count the percentage above 20 ms within ticks −7 through +62 relative to the camera switch, or −7 through +122 relative to pressing look-back, including its release.

| Route | Intervals | Display FPS | p95 ms | p99 ms | Above 20 ms % | Max ms | Camera % | Rear % |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| Le Mans 720 s | 42,417 | 59.11 | 25.00 | 25.00 | 16.20 | 37.50 | 16.29 | 16.22 |
| Donington | 12,241 | 59.72 | 16.67 | 25.00 | 2.25 | 58.33 | 2.49 | 1.42 |
| Istanbul Park | 12,287 | 59.94 | 16.67 | 16.67 | 0.96 | 25.00 | 1.28 | 0.57 |
| Washington | 11,865 | 57.89 | 25.00 | 25.00 | 17.74 | 33.33 | 14.15 | 19.27 |
| Shibuya | 12,293 | 59.97 | 16.67 | 16.67 | 0.50 | 25.00 | 0.54 | 0.52 |
| Le Mans 208 s | 11,631 | 56.74 | 25.00 | 29.17 | 24.86 | 41.67 | 26.23 | 22.90 |

The stock Le Mans run again had zero bulk tree rebuilds. The stress run streamed 37,210 updates with a maximum of 225. Check dawn and dusk separately on the next pass. Washington, Le Mans and this Donington run still miss the display p99 target. Camera input landed within one tick throughout. That checks the input schedule only. See the [Shibuya contact controls](ROAD_MATERIAL_RESPONSE.md#vehicle-contact-and-reflections-on-sampler-limited-devices-g510) for image validation.

#### Immediate presentation on Apple silicon (G514)

I saw slow frames after enabling G513 with SMAA and Original car reflections.
On Donington the cache sped up most frames. In the slowest intervals Metal
sometimes held the next drawable for close to 30 ms, followed by a short
frame. The pipeline trace showed no new requests or sky history resets
during the measured turns.

I traced GPU completion of the present command and the drawable's
`presentedTime` by drawable ID in a temporary build (`e6543164b718`).
Two pairs in reverse order used ticks 131–1759 of the Donington drive.
All times below are in milliseconds. The last column counts display
intervals longer than 33⅓ ms.

| Submission policy | Intervals | GPU completion interval p99 | GPU completion to display p99 | Display interval p99 | Long intervals |
| --- | ---: | ---: | ---: | ---: | ---: |
| Let drawable acquisition block | 2,917 | 29.41 | 21.92 | 37.44 | 80 |
| Commit the current frame, then wait for the preceding completion | 2,990 | 22.53 | 1.92 | 22.51 | 0 |

Only nine of the control GPU completion intervals exceeded 33⅓ ms. This
locates most of the outliers between GPU completion and display. It does
not identify an internal compositor policy. Waiting for the **current**
command to reach scheduled status instead cut the mean to 41.09 FPS.
Using two drawables cut it to 40.22 FPS. Reusing the scene centre sample
also helped but changed coverage on the Lacetti's rear lights. I kept
the original rendering passes and samples.

The release path registers a completion callback before committing each
present. After commit it waits at most 32 ms for the **previous** signal.
This keeps two frames overlapped without depending on the next drawable
to throttle bursts. A timeout or disconnected sender falls back to the
usual acquisition. There is no wait for scanout. Each surface owns its
own pending receiver and drops it on deactivation or reconfiguration.
A late callback cannot complete a later frame.

The opt-in requires a focused race window, scaled SMAA without MetalFX,
AutoNoVsync and the default two frames of latency on Apple silicon.
FIFO presentation and its paired clock are independent. Compare with
`GRID_METAL_IMMEDIATE_OVERLAP=0` in a developer build. See the
[release controls](GRAPHICS_AA_BENCHMARK.md#donington-with-original-reflections)
for engine frame intervals without the temporary Metal probes.

### 5. Acquire the drawable later only if the trace warrants it

Prototype preparing offscreen scene commands before acquiring the output. Require a view generation and an extent check before reconstruction and UI. Invalidate on resize, lost surfaces, minimize, restore or monitor change. Limit queued work and retain the current acquire path as a fallback. Reject if input-to-display latency rises, even with faster frame production. Revisit the scheduler only if earlier steps expose real GPU starvation.

## Windows and Android measurement notes (Q63)

See the [decisions and results](GRAPHICS_PLATFORM_RESULTS.md) and the
[separate quiet-PC repeat list](GRAPHICS_PLATFORM_RESULTS.md#repeat-on-a-quiet-pc).

### Vulkan daylight and presentation

**Choose the executable before the backend.** On Windows, the `dlaa`
feature enables Bevy 0.19.1's `dlss` and `bevy_render/raw_vulkan_init`.
`initialize_renderer` then calls `create_raw_vulkan_instance` even for
SMAA. On `919b7033756f` with the local timing controls, a request for
`WGPU_BACKEND=dx12` reported `backend=Vulkan` on the RTX 4070. Exclude
that run. Use the ordinary build for DX12, and require the actual
`renderer adapter=… backend=…` line in every run. Compare on/off within
one executable, backend, AA mode and resolution. A request alone cannot
identify the API.

**Check car reflections independently of atmospheric lighting.** The
backend-pinned comparisons below used the static 128-pixel sky cube for
cars. In `car_reflections::expected_adapter`, setting `WGPU_BACKEND`
leaves the predicted device type unknown even when the actual adapter
is discrete. The log says `source=wgpu-environment`, `level=static`
and `fits=false`. This is a different choice from the daylight probe
that G473 filters. Both arms still used the same reflections.

For the normal RTX 4070 workload, leave the adapter variables unset.
Check `source=vulkan-probe`, `backend=Vulkan`, `fits=true`, the original
256-pixel cube and the active packed receiver. Keep the same face
schedule for shots and timing. The number of reflection cameras varies,
so the main view can occupy several schedule positions within one
second even without a camera cut. Require exactly one main view per
rendered frame and check that its summed positions account for the
preceding views. Report these comparisons separately.

**Interpreting the counters.** In eight 675-tick BMW smoke runs, the
median number of pending command buffers per frame fell from 13 to 11
with daylight reuse in SMAA and from 14 to 12 in DLSS Quality on each
circuit. The GPU counters reported no bad or lost samples. These runs
verify that the render path changed. They do not measure a speedup:
two lost focus, and external load differed substantially.

The start and end of the render schedule ran on the same thread for
355 of 3,540 measured frames. Weight `GetThreadTimes` means by that
sample count and compare them only to the same frames' wall time. Use
`cpu_load × avg_ms` for process CPU milliseconds per frame, including
the worker pool. `r_submit` includes collecting pending encoders. The
normal graph calls `pending.take()` and `queue.submit()` in
`bevy_core_pipeline::schedule::submit_pending_command_buffers`. Time
them there; `FlushCommands::flush` is an explicit flush, and the final
screenshot/readback submission is separate. Collecting pending encoders
includes waiting for workers and does not measure total worker CPU.

**Automatic adapter, Vulkan 1080p, dynamic car reflections.** On the
RTX 4070 the ordinary 256-pixel path ran in all 16 windows. All 584
retained reports (26,644 render frames) had three near views per frame,
one far scenery view and the normal far sky cadence. All 72 matched
seconds also matched on mirror and reflection workload. Reuse activated
under the loading screen in all eight enabled runs. Both arms used
the same `919b7033756f` measurement executable as the static test below.

| Daylight reuse off → on | Matched / tick-aligned seconds | FPS | Stricter load subset | Handoff p99, ms |
| --- | ---: | ---: | ---: | ---: |
| SMAA | 40 / 102 | 40.88 → 42.53 | 20 seconds, +4.59% | 32.97 → 32.80 |
| DLSS Quality | 32 / 102 | 49.15 → 49.34 | 17 seconds, +0.02% | 31.98 → 31.89 |

SMAA gained in both orders (+5.45% AB, +2.21% BA), but Donington
contributed only one BA second. The seven four-run groups were all at
Istanbul (+4.47%). DLSS changed sign with order (+1.35%, −0.13%).
Of eight same-setting repeats only four had at least five matched
seconds; their median absolute FPS difference was 3.84%. The p99
direction in each mode could change on removing one second. Graphics
and memory clocks matched across all four interval boundaries in
12 SMAA and zero DLSS comparisons. Do not rank GPU costs on that basis.
External CPU load differed substantially between modes and from the
static tests. These runs do not isolate the cost of changing reflections.

None of the 6,561 frames met the 10 ms budget. With reuse enabled,
render plus extraction took a median 23.82 ms in SMAA and 20.06 ms
in DLSS. Even subtracting all of `r_encode` and `r_submit` left
13.70 / 12.68 ms, above budget in 68/72 seconds (34/37 strict).
This subtraction describes the remaining measured stages, not an
achievable speedup. Mesh preparation through specialization, resource
preparation and bind groups together took 9.17 / 8.70 ms.

Only 0.53 / 0.36 ms fell *inside* the reflection camera markers
(medians bounded by 0.38–0.92 / 0.24–0.75 ms allowing for rounding).
The graph start to first camera marker took 2.12 / 1.46 ms. Another
0.03 / 0.85 ms lay between the previous camera's last marker and the
main camera's first. These intervals include work outside the markers;
neither is a per-camera cost. Investigate preparation and the graph
prefix before adding more main-view command buffers.

**Automatic adapter, Vulkan 1440p, dynamic car reflections.** Both
orders ran on both circuits. The switch took effect under cover. All
16 runs passed the simulation and focus checks; only six pairs had
comparable seconds. No Donington BA seconds survived. Of 588 reports,
586 had the regular reflection schedule (30,945 render frames). In the
unmatched Donington SMAA BA trial two adjacent reports had 24 and 23
main camera records for 23 and 24 render frames respectively. This
failed the full per-view check. Do not shift the markers to make them
fit. Independently reconcile only the 23 already matched seconds, all
from runs without that discrepancy.

| Reuse off → on | AB / BA seconds (strict) | FPS | Strict change | Handoff p99, ms | All four clock readings close |
| --- | ---: | ---: | ---: | ---: | ---: |
| SMAA | 9 / 1 (2) | 54.46 → 55.21 | +4.54% | 26.49 → 36.63 | 10/10 |
| DLSS Quality | 10 / 3 (5) | 51.96 → 51.68 | −1.07% | 29.90 → 29.45 | 11/13 |

Neither +1.38% nor −0.54% exceeds the median absolute 1.71% variation
in four same-setting repeats with at least five seconds. SMAA also had
two trial handoffs over 50 ms versus none. No frame of 2,470 met
10 ms. With reuse, render plus extraction minus encode and submit
still exceeded 10 ms in 7/10 SMAA and 12/13 DLSS seconds. This is a
reason to repeat on a quiet machine, not a basis for a mode change.

**Vulkan 1080p, static car reflections, daylight reuse off → on.** RTX 4070, driver 621.47,
`919b7033756f` with measurement controls, single `dlaa` executable.
BMW from slot 12 of 12, Enhanced + Type2, AutoNoVsync, 2,400 ticks.
Both orders on each circuit. All 16 windows retained focus and had
valid GPU timestamps. Of 209 aligned one-second pairs, 133 met the
load limits, 102 also met the stricter limits. The table uses total
frames divided by total time in matching windows. Percentiles use
CPU handoffs in the overlapping ticks of each pair.

| AA | Donington FPS | Istanbul FPS | Combined FPS | Frames ≤10 ms | Handoff p99, ms |
| --- | ---: | ---: | ---: | ---: | ---: |
| SMAA | 73.42 → 75.13 | 73.57 → 75.05 | 73.49 → 75.09 | 2/4,731 → 20/4,835 | 19.00 → 18.82 |
| DLSS Quality | 66.17 → 66.42 | 68.13 → 68.51 | 67.17 → 67.48 | 0/4,663 → 4/4,688 | 19.90 → 19.83 |

SMAA gained in all four pairs. The median `r_submit` saving was 0.44 ms,
`acquire` was level and `r_encode` grew by 0.18 ms. The median frame
saving was 0.315 ms. The stricter subset gave 73.70 → 75.71 FPS.
DLSS Quality changed direction with order (65.73 → 66.74 AB;
68.27 → 68.05 BA). No repeatable DLSS throughput improvement here.
On the default arm, render plus extract averaged over 10 ms in each
matched second. Neither the main-world average nor the measured graph
span exceeded 10 ms in any of them.

For an order-balanced check, require the four launches on a circuit
(AB and BA) to cover the same part of the race. Both the start and end
ticks must each fit in a 15-tick range across all four launches. Each
retained second contributes one comparison in each order. SMAA kept 19
such groups (8 Donington, 11 Istanbul): **73.44 → 75.13 FPS**, with
handoff p99 19.24 → 19.33 ms. DLSS Quality kept 23 groups (12 and 11):
67.77 → 68.08 FPS. This is a sensitivity check on the same runs, not
additional trials. The 64 part and glass damage events across the eight
pairs, including their tick numbers, agreed between arms.

**Vulkan image check, daylight reuse off → on.** Separate 1080p windows
used one tick at most per frame with interpolation off and the same
33 requested ticks per circuit and AA mode. Compare only identical
recorded car and camera poses at the requested tick, with alpha 1.
All 66 DLSS Quality pairs and 65 of 66 SMAA pairs matched. At Istanbul
tick 925, the SMAA camera positions differed by 0.001 m on X and Y.
The same mismatch recurred on one retry. Exclude that pair.

All 66 hill-sector pairs matched. Both look-back and return sequences
also matched on each circuit. The camera descended 14.23 m from ticks
1460 to 1700 on Donington and climbed 17.62 m from 1325 to 1620 on
Istanbul. Unamplified comparisons of the selected hill, cockpit,
reverse and chase views showed no apparent lighting regression.
These stills check appearance at the sampled ticks, not motion between
them. The four pairs of runs agreed on 6,040 common samples of pose,
velocity and deformation. The captures do not contribute timing data.

**Vulkan 1440p, first pass.** All 16 launches completed with focus and
valid GPU timestamps. Native SMAA used 2560×1440, DLSS Quality used
1707×960 → 2560×1440. Only 47 of 176 tick-aligned seconds matched
external load (19 strict). All 129 rejected comparisons differed by
more than one logical CPU. Two reverse pairs changed from roughly 5–6
external CPUs to 15. A third had no aligned seconds. Reuse activated
under the cover in all eight default launches.

| Mode | Circuit | Matched seconds AB / BA | FPS off → on |
| --- | --- | ---: | ---: |
| SMAA | Donington | 5 / 0 | 69.30 → 68.62 |
| SMAA | Istanbul | 0 / 12 | 69.76 → 63.71 |
| DLSS Quality | Donington | 9 / 0 | 63.09 → 58.54 |
| DLSS Quality | Istanbul | 12 / 9 | 59.03 → 62.14 |

These are observations, not a 1440p speed verdict. Even Istanbul DLSS
changed direction with order. Render plus extract exceeded 10 ms in all
47 comparisons in both arms. With reuse, just 1 of 1,117 SMAA frames and
0 of 1,845 DLSS frames met 10 ms. The two fewer command buffers seen at
1080p also showed up at 1440p.

**Vulkan 1440p, adjacent reverse orders.** Run each circuit and mode
in a BAAB or ABBA block. Keep the executable, tick limits and load tests
from the first pass. All four combinations now had both orders: 68 of
200 seconds matched (30 strict). The table shows frame-weighted FPS,
plus the subset where the start and end ticks agree within 15 ticks
across all four launches. A is off, B is the existing Windows default.

| Mode | Matched seconds | FPS A → B | Strict FPS A → B | Four-launch groups | Four-launch FPS A → B | Handoff p99 A → B, ms |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| SMAA | 33 | 65.92 → 67.45 | 67.38 → 69.37 | 5 | 67.77 → 69.40 | 22.83 → 21.27 |
| DLSS Quality | 35 | 59.54 → 60.13 | 58.61 → 58.81 | 9 | 59.79 → 60.37 | 24.20 → 25.03 |

Median `r_submit` fell by 0.34 and 0.07 ms respectively; the median
paired change in acquire was zero. Both modes improved in both orders
at Donington but changed sign with order at Istanbul. The small DLSS
throughput change did not improve the handoff tail. With reuse, just
8/2,241 SMAA and 0/2,119 DLSS frames met 10 ms. Render plus extraction
still exceeded budget in every matched second in both arms. The graph
alone exceeded 10 ms in nine default SMAA seconds and none with DLSS.

**Where GPU timing starts matters.** `gpu_ms + g_gap` spans the graph
markers. In Bevy 0.19.1, the environment map downsample and filtering
systems queue commands *before* `RenderGraphSystems::Begin`. Batched
mesh copies also enter the pending list before that marker. With DLSS
the graph span increased in 66/69 comparisons (median +0.54 ms), but the
game PID's 3D engine utilization fell in both orders on both circuits.
Neither establishes the cost of the missing work. Measure from ahead
of the pending list as well, retaining the graph marker, and record
board clocks. Queue writes, presentation and display time remain
separate from either span.

Eight Vulkan smoke windows checked the earlier timestamp on 4,741
GPU frames. With daylight reuse, the median number of buffers before
the graph fell from 2 to 0–0.029 per frame. The interval before the
graph fell from 1.65–1.67 to 0.05–0.08 ms. The two measured intervals
summed to `gpu_ms + g_gap` within 0.011 ms in all 71 reports. This
verifies the timing boundary; these short runs were not load-matched.

**1080p repeat with clock samples.** Same executable, both orders,
16 new windows. There were 74 load-matched seconds out of 205 (37
strict). SMAA went from 73.46 to 76.64 FPS over 38 comparisons. Across
the original and repeat series, SMAA was faster in all eight pairs,
with median `r_submit` savings of 0.32–0.59 ms per pair. DLSS Quality
went from 63.98 to 65.74 FPS in the repeat but was faster in only six
of eight pairs overall. In the repeat, 47 of 2,933 SMAA frames and 2
of 2,384 DLSS frames met 10 ms with reuse.

Sample NVML at the start and end of each second. In 20 of the 36 DLSS
comparisons, the board with reuse reached P3 and a 5,001 MHz memory
clock at one or both boundaries. The control reported P0 and 10,501
MHz at both. In those 20 comparisons the graph took a median 0.645 ms
longer with reuse. Only five comparisons kept **all four** graphics
clock readings within 3% and memory clocks within 1% of each other;
the median graph time there was 0.02 ms shorter with reuse. All 38
SMAA comparisons met both clock conditions. These are endpoint samples,
not continuous clock traces. They show an association with clock state,
not proof that the graph itself changed or that clocks caused the change.

**Distance to 10 ms.** The 322 matched seconds from the four Vulkan
series all had a longer render-plus-extract interval than main-world
work in the default arm. Subtracting the *entire* `r_submit` interval
still leaves more than 10 ms in 305 seconds (178 of 188 strict). This
is a budget calculation with the rest of the schedule held fixed.
It does not predict the result of moving work between threads.

| Repeat, default reuse | Render + extract | Meshes + prepare + bind | Encode + submit | Render + extract minus submit |
| --- | ---: | ---: | ---: | ---: |
| 1080p SMAA | 13.23 | 5.25 | 5.31 | 11.48 |
| 1080p DLSS Quality | 15.11 | 6.50 | 5.54 | 13.26 |
| 1440p SMAA | 14.86 | 5.97 | 6.03 | 12.26 |
| 1440p DLSS Quality | 16.17 | 6.72 | 5.88 | 14.15 |

Values are medians of per-second stage sums in ms/frame. These are
wall intervals between schedule markers. `r_meshes` includes work from
the start of the render schedule through specialization. `r_submit`
includes collecting pending buffers. Only 2,262 of 22,162 render frames
started and ended on the same thread, so thread CPU samples alone
cannot identify how much of these intervals was spent waiting.

**Repeatability check.** Compare A to A and B to B within each of the
four series, circuit and mode, using the same tick and load limits.
Among same-setting pairs with at least five accepted seconds, median
absolute FPS changes were 2.51% (13 SMAA pairs) and 1.46% (12 DLSS
Quality pairs). Absolute changes in median paired `r_submit` were
at most 0.06 ms in SMAA, below every 1080p SMAA reuse saving. DLSS
showed up to 0.165 ms of variation, enough to cover the 0.03–0.15 ms
submit changes in its 1080p comparisons. The same-setting pairs reuse
the original runs and sample different seconds; these are noise checks,
not independent replications or confidence intervals.

**Vulkan presentation feedback.** Four separate 675-tick smoke runs
on the 165 Hz display used `AutoNoVsync` (actual Vulkan mode
`IMMEDIATE`). `VK_EXT_present_timing` exposed first pixel *out*, not
first pixel *visible*. Join `VK_KHR_present_id2` to the extracted frame
ID at presentation, then look up the camera and tick after log drain.
Compare consecutive nonzero timestamps only within the same swapchain,
stage and clock domain. The driver returned stage-local nanoseconds.
Do not subtract a CPU timestamp from them.

Across ticks 100–550 all 1,587 IDs had complete reports, but 68 stage
times were zero. [Vulkan defines zero as unavailable](https://docs.vulkan.org/refpages/latest/refpages/source/VkPastPresentationTimingEXT.html);
it does not establish that the image was dropped. Excluding both
intervals beside each gap left 1,450 of 1,583 intervals. None of the
four streams was complete. The [timing properties counter](https://docs.vulkan.org/refpages/latest/refpages/source/VkPastPresentationTimingPropertiesEXT.html)
changed across 838 usable intervals; the time domain ID, kind and
domain list counter stayed fixed. No display FPS or latency comparison
is based on these partial streams.

Repeating separately with FIFO (Vulkan mode 2, 165 Hz, four
1,810-tick runs) did not resolve the gaps. During ticks 430–1760
all 5,566 IDs returned reports, but 436 timestamps were zero.
Only 4,702 of 5,562 adjacent intervals remained. Of 20 paired camera
events wholly inside the range, none had uninterrupted timestamps
in both runs. Stop the presentation comparison in both modes.

### DX12 correctness controls

**DX12 activation check.** Two Donington smoke windows on the ordinary
Windows build (RTX 4070, driver 32.0.16.2147) finished 675 ticks with
matching poses. The default arm never reported reuse. Exclude both
windows from G473 timing. In each, warm-up reached the 900-frame cap,
then entered Restore. The `Done` messages reported 311.8 and 455.5 s.
Of the longest reporting intervals (261.8 and 407.4 s), 260.7 and
406.4 s fell inside `r_prepare`. That stage includes preparation of the
upscaling pipelines. The log shows `Rgba16Float` blit keys queued early.

A separate pipeline trace still had **347 of 437 pipelines pending**
at render frame 902, including all ten blits queued on frame 1. Of the
five environment filters, the two downsampling pipelines had left the
queue; copy, radiance and irradiance had not. `sky_filter::reuse` requires
an empty queue and all five ready. This rules out reuse at that point.
Windows recorded an application hang after the probe cameras appeared.
The trace ended before the first race tick, so it cannot identify the
exact blocking call or establish the queue state of the earlier runs.

**Restore stack samples.** A separate bounded run loaded Windows
`d3dcompiler_47.dll` (FXC). At frame 902, 361 of 437 pipelines were
pending, including all ten blits. The same worker was parked in
`prepare_view_upscaling_pipelines` → `block_on` on an asynchronous
pipeline task in both snapshots, 1.81 and 3.32 s after the water
probe started. Its cycle count advanced by 42,451. Eight other workers
each advanced by 3.03–3.07 billion cycles; all eight had `D3DCompile`
under DX12 render pipeline creation in both samples. This establishes
the blocking path in this run. It does not identify the exact blit,
prove a deadlock, or time the earlier unprofiled waits. A fix must
address the compilation backlog as well as avoiding a blocking frame:
releasing the cover with hundreds of pending pipelines cannot validate
daylight reuse or image quality.

DXGI returned statistics after every successful Present observed after
warm-up. Submission counters were consecutive. Of 343 and 316 adjacent
queries, respectively, only 136 and 234 advanced `PresentCount` by
exactly one. The others repeated the same count or jumped over counts.
`PresentRefreshCount` differences alone cannot supply a complete set
of per-frame display times.

**DX12 with the SDK compiler.** With the same non-DLAA executable,
set `WGPU_DX12_COMPILER=Dxc` and prepend the Windows SDK 10.0.26100.0
x64 directory to the test process's `PATH`. Verify the loaded
`dxcompiler.dll` and `dxil.dll` in each game process. Two separate
1,810-tick traces used DX12 on the RTX 4070. Both reported daylight
reuse under the cover. Frame numbers below use the render trace.

| Circuit | Last of 10 blits left pending | Last of 5 filters left pending | Restore | Done | Warm-up |
| --- | ---: | ---: | ---: | ---: | ---: |
| Donington | 239 | 234 | 360 | 421 | 34.625 s |
| Istanbul | 220 | 245 | 387 | 438 | 32.844 s |

No traced requests remained outstanding at Done. The first cockpit
view still coincided with 9 and 10 new requests respectively, including
interior ownership and exterior receiver depth. Another alpha-blend
request near the first camera change stayed pending for 8 and 9 frames.
Queue exit does not by itself establish compilation success. These
traces identify candidates for warm-up, not the cost of a camera cut.

Four shorter DXC windows with DXGI feedback finished warm-up in
24.4–29.8 s. Median pending command buffers fell from 13 to 11 on both
circuits with reuse. Just 1,207 of 1,773 consecutive DXGI query pairs
advanced by one Present. Separate this diagnostic from timing, and
keep the earlier FXC results out of the DXC comparison. Neither the
SDK search path nor the compiler override is a shipping requirement.

**DX12/DXC timing and visual rejection.** The next 16 windows ran
2,400 ticks each with native SMAA. The 58 matched seconds passed the
clock checks, but the image check below failed. Treat these numbers
as diagnostics of the affected build, not a basis for a speed claim.

| Resolution | Seconds AB / BA (strict) | FPS off → on | Strict change | Submit saved | Encode added | Handoff p99, ms |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 1080p | 25 / 8 (18) | 44.92 → 45.05 | −0.31% | 0.35 ms | 0.15 ms | 36.74 → 36.47 |
| 1440p | 18 / 7 (9) | 41.97 → 41.92 | −1.17% | 0.64 ms | 0.29 ms | 47.45 → 43.31 |

Submit decreased in 57/58 seconds, with a median acquire change of
zero at both resolutions. FPS changed sign between orders at both
resolutions. No measured frame in either arm met the 10 ms budget.

All 66 DXC screenshot pairs matched camera and car poses. Both
arms show misplaced car parts in chase and bonnet views, dark
geometry across the cockpit and overlapping car bodies. Of 66
comparisons to the Vulkan SMAA reuse control, 65 also matched poses
exactly; exclude Istanbul 925. Examples visible without amplification:
Donington 545, 1260, 1580 and 1590; Istanbul 1700 and 1740. Turning off
daylight reuse did not remove the defect. These separate Vulkan and
DXC builds alone do not isolate its cause.
Repeating the DX12/DXC reuse arm with the same executable, switches
and settings reproduced the faults at all six examples. The poses
matched the first run at all 66 ticks. The misplaced geometry itself
can vary: at Istanbul 1740 different parts of a car covered the same
chase view on the two runs.
`GRID_PERF_TEST=no_indirect` also left visible faults in chase, bonnet
and interior views. That switch marks the viewer camera only. Bevy
still preprocesses meshes on the GPU and other views can still use
indirect draws. The viewer's counted-draw policy alone therefore
cannot yet explain the pictures.

The same non-DLAA binary rendered the six examples correctly with
Vulkan, including a separate run without binding arrays. Disabling
parallel overlap or the bind-group cache on DX12/DXC did not remove
the faults. Keeping car parts separate changed which parts obscured
the view, but still left misplaced geometry on both circuits. Each
control matched the DXC run at all 66 poses. These are isolation
tests; in particular, disabling car batching changes the draw list.

**Indirect draw contract under investigation.** In Bevy 0.19.1,
`BinnedRenderPhase::render_batchable_meshes` excludes DX12 from counted multi-draw
even when the device advertises `MULTI_DRAW_INDIRECT_COUNT`. On that
backend it submits the entire allocated batch range. In contrast,
`prepare_preprocess_pipelines` selected the compacting writer using
the feature bit alone. `build_indirect_params.wgsl` then skips empty
batches and packs surviving commands at the start of each set. Only
the prefix is valid. The GPU metadata clear resets visibility counts,
not the indirect commands; `UninitBufferVec::clear` resets the logical
length and a sufficiently large allocation is reused. A fixed-length
reader can therefore reach commands left from an earlier use of the
buffer. Check the same eligibility decision at shader specialization
and draw time before drawing conclusions about DX12 performance.

An isolated GPU readback used the actual Bevy parameter shader and
synthetic visibility for two sets of three draws and a separate draw.
The same buffers went from six visible set members to two, then zero,
then six. On both DX12/DXC and Vulkan, the compact writer left four
then six old nonzero commands beyond the valid prefix. The fixed
writer zeroed those instance counts; the counted reader would have
consumed only the valid prefix. This held for indexed and non-indexed
draws in frustum, early, late and main variants. This reproduces the
contract error independently of any game image. In [F1605](../log/F1605.md)
changing the writer alone still left visible DXC defects.

**DX12 draw offsets.** Disabling parallel encoder finishing or switching
to the stock optics path still left overlapping cars and objects across
the cockpit on DX12/DXC. The Vulkan stock-optics control had neither.
Look below Bevy as well as at the compact/fixed draw contract.

An independent wgpu 29.0.4 test drew 16 points to an integer target on
the same RTX 4070. It mixed direct, indirect and multi-draw calls,
indexed and non-indexed, with nonzero base offsets. It read back four
values per point: vertex index, a named `let` from the instance input,
the same member read from a local struct copy, and a helper reading the
input struct. Vulkan matched all 64 values. On DX12/DXC, with indirect
validation enabled:

- In 12 draws the vertex index was correct, the named instance was
  twice the expected value and the copy and helper returned zero.
  For instance 97, the result was 194 / 0 / 0. The emitted HLSL
  confirms that Naga adds `first_instance` when creating the named
  value **and again** when reading it, but passes the unadjusted
  struct to the copy and helper. The vehicle overlay and linear lamp
  shaders also name an instance member before using it.
- The four direct draws immediately after an indirect draw with the
  same offsets as the previous direct draw lost **both** offsets.
  They returned the raw index 2 (indexed) or 0 (non-indexed) and
  instance zero. The DX12 command signature writes three root
  constants. `ExecuteIndirect` resets them, while the HAL's cache
  still remembers the last direct offsets. A repeated direct draw
  can therefore skip the necessary rebind.

A second test uses two instances per draw and a negative indexed
base. Its first point uses index 11, base vertex −3 and first instance
8. The original DX12 path returned `[8, 16, 0, 0]` instead of
`[8, 8, 8, 8]`. After the intervening indexed indirect draw, the
next direct draw repeats both bases. Check that point separately:
correcting only the shader would leave raw index 11 and instance 0
if the cache still suppresses the rebind.

Test applying vertex offsets once to entry arguments before any
expression, and mirroring the reset in the special-constant cache
only for signatures that write those constants. Cross the switches
independently, keep compute workgroup counts intact, and compare
the same poses with a fixed writer. The readback isolates API errors;
it does not establish how much of the in-game defect they explain.

### Additional command boundaries

**Additional view splits, Vulkan SMAA 1080p.** Keep F1619 overlap
and its early Type2 split. Compare one extra deferred encoder boundary
before transparency, one before post-processing, then both. Each row
has its own controls and four pairs (two circuits, both orders).
Positive time means a saving. Combined time is the median paired
difference of `r_encode + r_submit + acquire`, in ms/frame.

| Extra boundary | Matched seconds (strict) | FPS | Strict FPS change | Combined time saved | Handoff p99, ms |
| --- | ---: | ---: | ---: | ---: | ---: |
| Transparency | 27 (6) | 72.93 → 72.61 | 0.00% | −0.070 | 21.38 → 19.64 |
| Post-processing | 36 (13) | 75.67 → 76.23 | −0.96% | −0.025 | 18.74 → 18.21 |
| Both | 37 (22) | 74.51 → 73.53 | −0.90% | −0.140 | 19.88 → 20.05 |

Median buffer counts increased by one, one and two as expected.
The single-boundary FPS changes reversed with order. Both boundaries
together were slower in both orders. Transparency alone reduced the
handoff p99 in all four pairs, even when dropping any single paired
second from the pool. Repeats with the same setting varied by up to
3.07 ms. The apparent 1.74 ms improvement needs independent evidence.
These results favour retaining the current Windows schedule.

**Additional view splits, Vulkan DLSS Quality 1080p.** All 24 windows
used 1280×720 input and 1920×1080 output. Same controls and time
convention as above. The FPS change reversed with launch order in
all three comparisons. One Istanbul post-processing pair had no
matched seconds.

| Extra boundary | Matched seconds (strict) | FPS | Strict FPS change | Combined time saved | Handoff p99, ms |
| --- | ---: | ---: | ---: | ---: | ---: |
| Transparency | 33 (16) | 68.78 → 68.42 | +0.21% | 0.000 | 22.58 → 21.64 |
| Post-processing | 18 (3) | 61.74 → 60.86 | +0.07% | −0.025 | 21.72 → 22.73 |
| Both | 38 (22) | 61.74 → 62.38 | −0.02% | +0.055 | 22.94 → 22.74 |

Pooling can hide a regression in the individual pairs. The
transparency split lengthened p99 in **each** pair by 0.50–1.20 ms,
despite the shorter pooled p99. Handoffs over 25 ms rose from 4/2,214
to 12/2,200. With both splits, p99 improved in three pairs, but
worsened by 0.82 ms in the strict pool. Removing one matched second
could reverse the pooled p99 result in every row. None of the three
changes warrants a new Vulkan default. Even removing all submission
time would leave render plus extraction above 10 ms in every matched
second on both sides, holding the other stages constant.

**Final graph submission.** In another 24 SMAA windows, 46,933 handoff
intervals (ticks 430–2350) each contained one submission from the graph's
pending list. The extra splits added 1, 1 or 2 deferred encoders, without
adding submissions there. Time saved in `pending.take() + queue.submit()
+ acquire` was −0.037, −0.048 and +0.024 ms in 16, 18 and 19 paired
seconds respectively. With both splits the apparent saving was +0.041 ms
in AB but −0.001 ms in BA. These numbers exclude other queue users.

**Why a split can appear to add 1.3 buffers.** In the DX12/DXC
transparency comparison, one Istanbul pair had only one matched second.
Its mean count rose from 10.0 to 11.3. The first `no visible cover`
fallback left 6 of 25 render frames in the control report and 5 of 27
in the split report. Without an opaque backing the two backing and
two optical replay boundaries can all disappear. This predicts
`11 − 4 × 6/25 = 10.04` and `12 − 4 × 5/27 = 11.26`. Both round to
the observations. This is a reconstruction, not per-command DX12
telemetry. Keep the failed count check in the results.

Five fixed-step Istanbul controls used the same executable and camera,
with `GRID_LAMP_AREAS=1`. For every tick 620–680, both DX12/DXC and
Vulkan without bindless used the stock path. Both used encoded
replay throughout that range with `GRID_LAMP_SMALL_PX=0`. Normal
bindless Vulkan retained replay at the default threshold. Compare
unique ticks: a driving tick can span more than one render frame.
This isolates the existing small-cover decision from the new split.
It does not explain the DX12 geometry defects.

Only seven seconds matched in the DX12/DXC transparency test. FPS
changed by +3.35% overall, +2.76% without the count outlier, and
−2.26% in the two strict seconds. Handoff p99 rose from 48.05 to
50.72 ms overall. Do not select a DX12 schedule from these data.

The other two DX12/DXC trials also failed to show a repeatable gain.
Post-processing alone had nine matched seconds, all at Donington,
none strict. FPS rose 15.39% in AB but fell 7.23% in BA. With both
splits there were ten seconds, nine in AB. FPS went from 50.99 to
50.31 (−1.33%, strict −3.69%), handoff p99 from 31.13 to 34.82 ms.
Excluding the one second with only 1.8 extra buffers instead of two
gave −0.90%. The pair median passed the original count check. This
second crossed glass damage around tick 1703, not the earlier cover
threshold. Of 20 Istanbul reports containing the **first** fallback
in the five DXC series, 18 fit the four-boundary model alone and two
were compatible with one additional sky refresh.

### Pipeline warm-up and camera changes

**First cockpit view, Vulkan SMAA 1080p.** With no saved application
pipeline cache, trace descriptor requests in separate 1,810-tick
windows. Compare the current warm-up with either a covered interior
view or stock and hidden reflection specimens. Each comparison uses
the same control on its circuit. Count a move only for a unique match
of label and descriptor fingerprint which left the pending set before
the cover lifted. The fingerprint does not identify shader bytecode.

| Circuit | Late requests: control / interior / reflections | Of those, at first cockpit entry | Covered interior frames / ms |
| --- | ---: | ---: | ---: |
| Donington | 10 / 0 / 9 | 9 / 0 / 9 | 12 / 308 |
| Istanbul | 12 / 1 / 10 | 10 / 0 / 10 | 12 / 287 |

The nine and ten first-entry requests appeared at ticks 1261–1267.
They covered the shadow prepass, interior ownership, exterior envelope
and receiver depth. All left the pending set one render frame later.
With the interior preview, all 19 matching descriptors appeared and
left the pending set within the covered cockpit phase. The chase view
returned for 25 and 23 frames respectively before driving started.
The reflection specimens moved only alpha-blended requests outside
that entry. The remaining late Istanbul request with the interior
preview belonged to an opponent at tick 1703.

With independent copies of the same saved Vulkan pipeline cache on
each circuit, all six windows reported `loaded`. The same 9 and 10
first-entry fingerprints moved under cover with the interior preview,
and none with reflection specimens. Late request totals were 9 / 0 / 9
and 12 / 2 / 10 respectively. The 12 preview frames took 288 and 366 ms.

With DLSS Quality (1280×720 to 1920×1080) and no application cache,
the totals were 11 / 2 / 9 and 12 / 0 / 10. The preview moved all 9
and 10 first-entry descriptors; reflection specimens again moved none
of them. On each track only the `pbr_prepass_pipeline` fingerprint
differed between the sets moved with SMAA and DLSS. Preview duration
was 366 and 319 ms, followed by 23 and 22 restored chase frames.

On DX12/DXC the totals were 10 / 0 / 9 and 11 / 0 / 10. Both trials
moved an alpha-blended request that otherwise stayed pending for nine
frames at ticks 234 and 232 respectively. Only the interior preview
moved all 19 first-entry requests. It took 595 and 581 ms, then the
restored chase ran for 67 and 57 frames. No new requests appeared at
ticks 1410–1529 in any of these 24 traces. The DXC geometry faults
still prevent using those runs to judge visual correctness.

The phase durations are not paired loading-time differences. These
instrumented windows establish which requests moved, not the size of
a hitch or a steady-state FPS gain.

**Automatic adapter with dynamic reflections.** Repeated all three
variants with Vulkan chosen automatically on the RTX 4070 and the
normal 256×256 near cube. In all 324 complete driving reports, 17,920
render frames accounted for 53,760 near views (two scheduled plus the
view-facing extra), 17,920 far scenery views, 5,971 far sky views and
2,820 mirror views. The four sky faces differed by at most one draw
within each report. No working views were active.

| 1080p | Late requests: control / interior / reflections | First entry | Covered interior frames / ms |
| --- | ---: | ---: | ---: |
| Donington SMAA | 10 / 0 / 9 | 9 / 0 / 9 | 12 / 445 |
| Istanbul SMAA | 11 / 1 / 10 | 10 / 0 / 10 | 12 / 299 |
| Donington DLSS Quality | 11 / 0 / 9 | 9 / 0 / 9 | 12 / 324 |
| Istanbul DLSS Quality | 12 / 0 / 10 | 10 / 0 / 10 | 12 / 395 |

The interior preview moved all 38 first-entry requests into its own
phase; reflection specimens moved none of those 38. The sole late
request after preview was an opponent's alpha-blended mesh at tick
1704. No new request appeared during ticks 1410–1529. The original
chase view ran for 20–24 frames before motion in the preview runs.

**Fading glass.** In nine Vulkan SMAA traces without the reflection
specimens, a dithered `StandardMaterial` request on the second opponent
appeared on the first crack or one frame later and left the pending
set after one frame. It matched an existing warm-up specimen except
for `VISIBILITY_RANGE_DITHER` in both shader stages. The faded pane
copy was already covered; its descriptor differed only in material
layout. The stock optics specimens moved the exact source descriptor
under cover in all three trials (empty and loaded caches with static
reflections, and automatic reflections). The six DLSS Quality traces
and three non-bindless DXC traces already had their corresponding
source variant before driving.

In 15 separate Vulkan submission traces, each of two glass changes
coincided with two frames of reduced overlap (one instead of five).
In 14 starts those intervals were contiguous; in one the changes were
three render frames apart and the normal count returned in between.
All 15 had an extra two deferred buffers on frames +1…+3 relative to
the first change. These counters do not identify a fallback reason.

An independent fixed-step comparison with automatic reflections moved
the same descriptor from tick 1703 to warm-up frame 70. There were
no pending requests around either crack in the trial. Yet both runs
lost the optical replay on ticks 1703–1706 and recovered it at 1707.
Both also went from 59 routed windows to 58 and back, with the same
pod and cover counts. `lamp_linear_trial::redirect` needs the new
material binding; a compiled pipeline alone cannot make that binding
available. In all 15 submission traces the reduced overlap coincided
with fewer routed windows at the same pod and cover population.
This is aggregate evidence, not a per-entity fallback trace. The
five frames spanning the loss and recovery looked alike in the paired
views. Donington retained replay throughout ticks 1690–1720.

In the DXC outlier above, the control's 62 render frames included
only the last of the four reduced-route frames; the trial's 60
included all four. With one full sky refresh in each interval,
`11 + (2 − 4)/62` and `13 + (2 − 16)/60` round to the observed 11.0
and 12.8. The rounded reports also permit other refresh counts. Keep
the original count test; there is no per-frame DXC submission trace.
Comparing static with dynamic reflection controls, 34/38 first-entry
fingerprints matched exactly. The other four were prepasses differing
only in the vertex and fragment shader asset IDs. Keep the original
fingerprints for within-configuration matches: asset indices alone
cannot establish shader identity across processes.

**Cockpit handoffs without the preview.** In the 64 Vulkan daylight
timing runs and 24 additional SMAA split runs above, the first interior
frame took more than 25 ms between consecutive swap-chain handoffs in
88/88 runs. It was the slowest handoff of the entry window in 85.
The median was 36.22 ms, versus 16.40 ms for the median of interior
frames 12–23 after the cut. This is a within-run diagnostic across
configurations and load levels, not an A/B estimate.

The same pause recurred when returning to the interior from look-back.
The standard event windows overlap by ten ticks: in 75/88 runs the
look and return windows reported the very same frame as their peak.
Keep the original windows for comparisons, but identify each turn
by the adjacent eye quaternions (`abs(dot) < 0.5` within 12 ticks
of the input). In separate windows 1410–1469 and 1470–1529, the first
reversed frame had a median interval of 20.95 ms (9/88 over 25 ms);
the first forward frame had 36.01 ms (88/88 over 25 ms). The six
SMAA descriptor traces above had no new requests at that return.
Moving first-use compilation alone cannot explain both peaks.
For each run, subtract eight times the settled median (frames +12
through +23) from the sum of the eight handoffs after each cut. The
median excess was 2.13 ms after entry and 15.20 ms after return.
The first entry handoff was longer than any of the following eight
in all 88 runs. Measure the first frame separately from those eight:
moving work out of the latter might leave the main hitch intact.

**When the mirror resumes.** Add the 24 Vulkan DLSS split windows
to the 88 above. From the first report, accumulate `render_frames`
and count order −1 views in each interval. Require one main view per
frame, with exactly as many main views in position 1 as mirrors in
position 0. Fit two contiguous mirror intervals, allowing each of
their four boundaries to move independently by up to six frames from
the observed entry, reversal, return and exit. This is a reconstruction
from counts, not a per-frame camera trace.

In 111 of 112 windows exactly one schedule fit every report. It starts
at entry, stops at look-back, resumes **one frame after** the forward
view returns and stops at exit. One Istanbul run had both turn
boundaries in one report and admitted two schedules. In the 111 unique
fits, the first forward handoff was longer than the second in 109.
Medians were 36.26 ms, 24.62 ms and 17.12 ms for first, second and
settled. All 111 first handoffs exceeded 25 ms; 47 second handoffs
did. `place_mirror` tests glass against the viewer frustum in `Update`,
before Bevy updates frusta in `PostUpdate`. The timing fits that
ordering. Removing work in the live mirror alone is unlikely to remove
the first return stall.

With dynamic reflections, the mirror and main camera move between
schedule positions. Reconstruct the four far sky faces in their
12-frame cycle (one every third frame), with the scenery face and
three near faces every frame. A mirror in position 5 coincides with
a sky face; otherwise it is in position 4. Check the main counts at
positions 4–6 independently. Each of the 12 automatic-adapter traces
admitted one phase and one mirror schedule, again 0 / 0 / +1 / 0.
Eight of the 12 first entries and five returns coincided with a far
sky face. A matching average face count need not mean identical work
on the cut frame.

There is an exception to the usual three near faces. `packed_far::view_face`
returns `None` within 0.5 m of the cube centre, leaving only the two
priority faces. In two later Istanbul traces, the main view appeared
once at position 3 with exactly one fewer near view, no far sky and
no mirror on that frame. The closest recorded eye positions at tick
1500 were approximately 0.499 and 0.498 m from the car-local point
(0, 0.5, 0). This fits the threshold; the logged transforms are rounded.
Keep affected reports out of phase-controlled comparisons.

**Mirror isolation, Vulkan SMAA 1080p.** In four additional pairs
with static reflections, replacing the mirror image removed all
1,220 mirror draws. Median first entry handoffs were 34.55 → 25.54 ms
and first returns 32.18 → 30.54 ms. The second return handoff, where
the mirror normally resumes, was 22.67 → 17.17 ms. Only one entry
and no returns met the full load controls. Treat these numbers as
diagnostic: the image changed, and the large first-frame pause and
both image-data bursts persisted without the mirror.

In the original 112 static-reflection runs, 220 complete ten-report
blocks contained 30,795 mirror views. The median of block means was
0.480 ms GPU time per mirror view, of which 0.023 ms was shadow work
(largest block mean 0.037 ms). All had three cascade markers. Across
256 individual reports with a mirror every frame, CPU encoding within
its markers took a median 0.60 ms, including 0.14 ms for prepass and
shadows together. The interval before the first marker can include
the preceding camera's encoder finishes and is excluded. Skipping
empty cascades would have to help largely outside the GPU shadow
passes to recover substantial frame time.

**Where the cockpit time goes.** The mirror is the order −1 Core3d camera.
In DLSS the 4× opaque companion also has order −1, but runs
`OpaqueCompanionGraph`. An order-only lookup among extracted cameras
can return either camera. With the normal High shadow configuration,
verify the mirror's Core3d counts against frames with nine shadow views
instead of six. This check does not apply when suppressing mirror cascades.

Identify a transition by a partial mirror count and one order-0 view
per rendered frame across its two schedule positions. Compare the
slowest render frame in that reporting window to the slowest in the
next full mirror window. `rworst` has no frame ID, so this locates
work around the transition without identifying the exact frame.

| Transition | Paired windows in 88 runs | Median extra `r_meshes` | `r_queue` | `r_prepare` | Higher `r_meshes` |
| --- | ---: | ---: | ---: | ---: | ---: |
| First cockpit | 76 | 5.00 ms | 0.40 ms | 1.90 ms | 74/76 |
| Return after look-back | 86 | 5.55 ms | 1.80 ms | 3.35 ms | 82/86 |

Both resolutions and both AA modes showed the increase. None of those
162 transition maxima recorded a regular mesh upload. `r_meshes`
includes extraction command application, asset and mesh preparation,
view creation and specialization. When a camera stops, Bevy drops
its per-view material pipeline IDs and shadow phases. Count what is
rebuilt on reactivation before choosing a retention strategy.

The 24 separate Vulkan SMAA runs timed `pending.take()` and
`queue.submit()` by frame ID. On entry and return the camera stamp
already preceded the previous handoff in all 48 cases. The interval
to the next handoff exceeded the median of frames +12 to +23 by at
least 13.70 ms; the largest increase for the two calls together was
1.68 ms. This rules out the final graph submission as the main source
of these pauses. It does not measure asynchronous encoder work that
finished earlier.

**Bounding the slow frame.** A render frame cannot start before the
preceding `present_done` or its own camera stamp. It reaches `Clean`
before the `present_done` system runs in Cleanup. Therefore the
interval from the later stamp to handoff must cover at least
`rworst.total − rworst.cleanup`, allowing 0.102 ms for rounding.
Accumulate report boundaries by `render_frames`, widen both ends by
two IDs and keep only a unique candidate at least two frames inside
the nominal report. This is an inference; test it against per-ID
stage traces. In the 111 unique schedules above it selects 55 entries
and 53 returns. All had higher `r_meshes`, `r_queue` and `r_prepare`
than the other frames in their report. Median excess `r_meshes` was
5.16 and 7.75 ms. Only two of the selected returns were on Istanbul.
These subsets favour pronounced stalls and cannot estimate a general
speedup.

**Repeat noise at the camera cut.** Pair each setting with its own
repeat, using the same circuit, AA mode and resolution. Across 120
static-reflection windows (the four daylight reuse series, six split
series and batched mesh writes), the median absolute difference in
first handoff was 3.48 ms at entry and 5.01 ms on return. Covering
the whole event with matched load, including the handoff crossing the
start and the last of the 24 sampled frames, retained just 12/60 and
6/60 comparisons. Their medians were 1.69 and 1.34 ms. Subtracting
the median of frames +12…+23 did not consistently reduce this noise.
Keep the raw and baseline-adjusted values. These small control sets
do not establish a universal cutoff for a useful improvement.

### Cockpit target allocation

In all 136 static-reflection Vulkan timing
windows (112 plus 24 submission traces), the image event counter had
two large bursts around the interior sequence: one at entry and one
on return from look-back. `resize_mask` shrinks the three attachments
to 1×1 outside the interior. Restoring the 2048² RGBA8 cabin depth
and full output-size R16F ownership mask with `Image::new_target_texture`
allocates 20,434 KiB of zeros at 1080p or 23,584 KiB at 1440p. The
corresponding report totals were 20,646–20,815 and 23,767–24,521 KiB,
including other images. These are CPU asset events, not measured GPU
traffic. The shell's D32 attachment already has no source data.

Bevy clones dual-world image assets during extraction. On a descriptor
change `GpuImage::prepare_asset` creates a texture with those bytes.
Both colour passes clear their attachments, including the white
fallback for incomplete exterior depth. Test data-free targets with
`copy_on_resize` off from the initial placeholder onward. Keep all
dimensions, formats, handles, visibility decisions and clears. Check
both transitions, the first visible frame, resizing and restart.

Eight instrumented Vulkan 1080p windows with automatic reflection
selection tested exactly this allocation change. Across four control
runs there were eight bursts of 20,755–20,806 KiB. With no source
pixels, the largest report in the same cut windows was 413 KiB.
All eight runs had a unique mirror schedule, confirmed against
per-frame data. The first handoff was the slowest render in its
report at all eight entries, but only five returns. In the other
three the slowest render was the next frame, when the mirror resumed.

| First frame minus settled median, ms | Entry, original → no data | Return, original → no data |
| --- | ---: | ---: |
| Extraction | 6.18 → 0.09 | 6.07 → 0.13 |
| Start through mesh preparation | 3.87 → 1.32 | 4.39 → 1.16 |
| CPU handoff | 13.18 → 5.45 | 16.04 → 5.26 |

These are medians of four traces per arm, not an FPS comparison.
The extraction excess on turning away, when both targets shrink,
was small in both arms (0.29 / 0.33 ms). The return still incurs
queueing and resource preparation on the first frame and additional
specialization on the second. Check uninstrumented handoffs separately.

The longest **handoff** need not be the longest **render** above.
In the first nine frames the median handoff peak changed from 31.25
to 21.93 ms at entry and from 32.83 to 22.98 ms at return. In two
of four trial returns the mirror frame was the longest handoff.
Even including that frame and extending the search to 24 frames,
the peak fell in all four traced pairs at both cuts. The paired
median drops were 9.45 and 7.22 ms. These measurements include the
cost of tracing. Preserve the peak, the sum of the first nine
intervals and the settled median as separate checks.

**Final allocation comparison without the stage trace.** The same
release executable selected the original or empty targets, with the
live 512×128 mirror and automatic 256 car cube. Sixteen pairs covered
both circuits, both orders, 1080p and 1440p, SMAA and DLSS Quality.
All 33,744 common simulation samples passed, allowing eight matched
glass events in overlapping presentation intervals. All 32 schedules
had one solution: the mirror resumed on the first entry frame but the
second return frame. The analysis covered 69,875 render frames. All
32 original image bursts (20,674–20,796 KiB at 1080p, 23,799–23,935
at 1440p) disappeared. The corresponding trial windows peaked at
1,085 and 1,060 KiB. At 1440p all eight Istanbul runs still showed
a persistent ≥200 MiB GPU commitment step near first entry, in both
arms. There was no such step in the 16 runs at 1080p.

| Cut, all 16 pairs | First handoff medians, ms | Worst of 9 medians, ms | Paired peak saving, AB / BA | Worst of 24 lower | Handoffs >33⅓ ms in 24 frames |
| --- | ---: | ---: | ---: | ---: | ---: |
| Entry | 34.55 → 24.67 | 34.55 → 24.72 | 5.51 / 11.64 ms | 15/16 | 13 → 5 |
| Return | 35.60 → 24.32 | 36.38 → 26.91 | 9.52 / 10.22 ms | 16/16 | 31 → 2 |

These are descriptive medians across the recorded launches. Median
paired peak savings were 10.49 and 9.54 ms; the corresponding absolute
same-setting differences were 3.45 and 1.57 ms. In eight trial returns
the longest handoff moved to the second frame. No first-frame win was
lost when including the next eight frames in the maximum. The **sum**
of nine fell in only 9/16 entries and 12/16 returns. Entry AB lost
19.83 ms on this sum while BA gained 8.64 ms. This is not a uniform
improvement across the sequence.

No entry passed the full load match. Four returns did (one AB, three
BA); all four had matching clock ranges and equal reconstructed view
counts across opening and settled sequences. Only one matched the
exact opening order, and none had equal mirror fractions over the
surrounding one-second reports. The four peaks fell by a paired median
7.04 ms, versus 1.24 ms absolute variation in three matched repeats.
Only one return passed half load tolerances (4.57 ms lower peak).
The allocation and extraction evidence is stronger than the timing
estimate. The same opening reports remained compatible with eight
sky refreshes in both arms: the allocation change is independent of
the preview experiment below.

| Driving intervals | Matched seconds (strict) | FPS | Strict change | Handoff p99, ms |
| --- | ---: | ---: | ---: | ---: |
| 1080p SMAA | 47 (21) | 65.87 → 66.26 | +0.98% | 23.23 → 22.52 |
| 1080p DLSS Quality | 46 (18) | 59.53 → 59.69 | −1.02% | 22.84 → 24.54 |
| 1440p SMAA | 19 (7) | 62.43 → 61.01 | −5.69% | 25.38 → 22.46 |
| 1440p DLSS Quality | 35 (21) | 57.98 → 57.79 | −1.00% | 24.36 → 24.19 |

The 1440p SMAA decrease occurred in both orders (−0.43%, −3.18%).
Donington contributed only BA. Same-setting repeats with at least five
seconds varied by a median absolute 0.90% at 1080p and 3.59% at 1440p
(six repeats each). Retest the possible 1440p regression without other
workloads. The change only replaces allocation on size changes.

**Image checks on the frozen allocation trial (`919b7033756f` base).**
The first series matched 232/232 pairs on both tracks at 1080p with
SMAA and DLSS Quality. The second matched 138/138 more: SMAA and DLSS
Quality at 1440p, DLAA and DLSS Balanced, Performance and Ultra
Performance at 1080p. The second series sampled shadows off, low,
medium and high across those cases, not every combination. In total
there were 740 original images and 14,860 common deformation samples
(6,040 + 8,820). Exact matches refer to camera, car and simulation
state, not RGB identity. The requested and rendered frame IDs agreed
for all 40 first transitions (16 + 24), including the return from
look-back. This matters when the same simulation tick is drawn twice.

Normal-scale review of the entry, return and overview sheets showed no
visible loss of interior coverage, mirror content or body occlusion.
One DLSS Performance trial showed the FPS overlay. Both logs confirmed
the prepared 960×540 input and 1920×1080 output. The other verified
DLSS inputs were 1707×960 for Quality at 1440p and 1114×626 / 640×360
for Balanced / Ultra Performance at 1080p. Use the prepared dimensions
for this check: the surface size alone does not establish the DLSS mode.

**Resize, damage and restart.** In separate interactive Donington
checks with the new targets, force the left mirror off and smash the
windscreen. Resize in head view at ticks 1280 and 1380. Both SMAA and
DLSS Quality reported 1920×1080 → 1536×864 → 1920×1080. DLSS prepared
1280×720 and 1024×576 inputs for the corresponding outputs. Restart
through the pause menu and drive the second race to tick 2400.

| Mode | Restart tick | Head-view frames handed off, first / second race |
| --- | ---: | ---: |
| SMAA | 1857 | 397 / 389 |
| DLSS Quality | 1803 | 240 / 261 |

Both second races reached head view again at 1920×1080. Both runs
exited normally with no image extraction or copy errors, GPU validation
errors or lost/bad samples. SMAA logged lamp replay fallbacks for
material identity and pending or failed pipelines. These runs check
the target lifecycle, not frame rate or lamp replay coverage.

**Preview and subsequent encoder work.**

The first entry handoff also precedes a burst of additional encoders.
In all 24 submission traces, subtract six ordinary deferred encoders,
one per extra split and one per reconstructed mirror draw.
The first interior frame had no excess; frames +1 through +8 each
had two extra encoders. In separate traces the pending list was
nonempty at offsets 0, 1, 3 and 5. The sky reuse check runs before
the render queue processes new requests. A pending list on the prior
frame resets history, after which two full filters must complete
before reuse. This predicts exactly the eight offsets. Encoder counts
alone cannot identify which commands ran.

Six further SMAA windows recorded pipeline requests and command counts
together. Both the control and staged filter repeated the offsets above
on both tracks. Previewing the cockpit under the loading cover eliminated
all four pending markers and all eight excess pairs at entry on both
tracks. At Istanbul a later request still led to three excess pairs at
ticks 1704–1707 in all three variants. Outside resets, every two-buffer
event in the staged runs was followed by a one-buffer event: 11 pairs
at Donington and 13 at Istanbul. No such pair appeared in either
unstaged variant. The first handoff still precedes this extra work;
measure it separately from the next eight.

As a cross-check on runs without submission tracing, use only the
reports containing frames +1…+8. Subtract ten buffers per frame,
one per Core3d camera draw and one per native companion draw from the
rounded total. Enumerate all remaining two-buffer counts compatible
with the printed tenth. The control with reuse disabled fit two extra
buffers per frame in all 25 such reports from 24 runs. Outside these
windows SMAA can lose optical boundaries, so this is not a general
refresh counter. In the first four untraced SMAA comparisons the
control bounds always admitted eight refreshes, the preview bounds
never did, and three pairs had disjoint ranges. This does not show
which individual frames ran the filter.

Outside cuts, 289 isolated two-encoder refreshes matched expiry,
height or travel thresholds. Against the median of offsets −8…−5
and +5…+8, `take + submit` rose by a median 0.135 ms, but only
188/289 increased. These nearby frames describe the shape of the
work, not a paired comparison of staged and whole filtering.

### Binding creation and mesh uploads

Six separate 1,810-tick profiling
runs exercised chase, bumper, bonnet, cockpit and look-back. The
timers surround group creation and its argument preparation, not the
draw or GPU execution. These are means per frame with that path active.

| Backend | Circuit and AA | Optical seed/merge groups | µs/frame | Type2 groups | µs/frame |
| --- | --- | ---: | ---: | ---: | ---: |
| Vulkan | Donington SMAA | 4,436 | 30.23 | 15,540 | 115.97 |
| Vulkan | Istanbul SMAA | 4,058 | 35.96 | 17,578 | 141.50 |
| Vulkan | Donington DLSS Quality | inactive | — | 12,516 | 116.88 |
| Vulkan | Istanbul DLSS Quality | inactive | — | 15,300 | 139.25 |
| DX12/DXC | Donington SMAA | 4,520 | 14.87 | 15,834 | 564.40 |
| DX12/DXC | Istanbul SMAA | 4,352 | 13.05 | 21,947 | 641.04 |

The optical counts cover the non-jittered replay path only. Four
resource keys recurred there. Type2 used 16 keys at Donington and 20
at Istanbul, including the alternating history views. Offline replay
of these IDs with a two-frame lifetime and a reset after an inactive
frame found 8,462 possible optical hits and 60,862 possible Type2 hits
on Vulkan. On DX12/DXC the corresponding counts were 8,790 of 8,872
and 37,745 of 37,781. Compare only within a backend: the executables
and load conditions differed. This only models reuse. Actual lookups
must include the complete buffer
range and layout, keep the current dynamic offset at draw time and
release references as the owning images change. Measure the effect on
frame time and retained memory independently for each pass.

The six traces also give a cross-check for the experimental cache
counters. With motion blur enabled, Type2 made 14 requests per active
frame without softening (3,135 frames) and 17 with softening (3,225).
The optical path made four on 4,263 frames and two on 157. Sample
before the current frame. In consecutive 120-frame intervals, count
hits and creations together and compare with the expected number of
requests. Report full-rate intervals separately. A shortfall might
mean a cheaper optical path, a skipped pass, an owner reset or a
capacity bypass. A positive cumulative hit count alone does not show
that reuse continued after a restart.

**Eligibility.** The Le Mans 24 event runs a lighting timeline. In an
Enhanced Vulkan window with staged updates requested, the sky mix changed
as the clock advanced from 15:00 to 16:00. Neither daylight reuse nor a
staged publication appeared in 2,550 ticks. The `timeline_lighting apply`
line logs only the first sample; use `drive_time_of_day` to check progress.

**Batched mesh writes, Vulkan SMAA 1080p, static reflections.**
Four pairs supplied 36 load-matched seconds, 18 strict. F943 reduced
median queue calls per frame from 167.05 to 1.0, adding a copy encoder.
The `r_meshes` stage shortened in 33/36 seconds, by a median 0.27 ms
(0.31 AB, 0.22 BA). All eight seconds matched across both orders saved
time there. Median absolute same-setting differences in this stage
were 0.02–0.09 ms across the four repeat pairs.

FPS rose from 64.38 to 65.35 (+1.51%, strict +2.68%, AB +2.86%,
BA +0.36%, same ticks across orders +0.74%). Same-setting repeats
showed a median absolute 1.10% FPS change. Handoff p99 was
21.45 → 20.89 ms. Only 2/2,334 → 0/2,370 frames met 10 ms. Process
CPU time per frame did not consistently decrease. The original graph
timestamps exclude the copy; measure from the start of the pending list
and check the normal reflection workload before choosing a default.

PDH process GPU `Total Committed` was a paired median 245 MiB higher
with staging. Three of the four staged runs stepped up around cockpit
entry and one already had higher commitment before entry. The four
paired controls did not step up, but **10 of 28** same-binary 1080p
controls with default switches did (1/14 Donington, 9/14 Istanbul).
Across 80 static 1080p SMAA drives including other diagnostics, all 20
post-warm-up changes of at least 200 MiB were increases of 255.91–259.95
MiB. Nineteen fell in the report containing the first interior render
ID and one in the preceding report. All persisted into the final five
reports. No such step occurred in 16 static 1440p SMAA drives.
This is consistent with Vulkan's 128–256 MiB device allocation blocks
under `MemoryHints::Performance`. PDH does not identify an allocation
or measure resident VRAM. Do not attribute a whole block to the mesh
scratch or infer that removing CPU image data removes the GPU targets.

Separate the first report after warm-up (which may straddle the end
of loading) from later changes. In the 16 automatic 1080p daylight
tests, seven of eight SMAA runs already reported 2,650–2,682 MiB at
that boundary. The eighth began at 2,401 MiB and stepped up 258 MiB
at entry. None of the eight DLSS Quality runs stepped up by 200 MiB
after the boundary. All eight static SMAA cockpit-preview comparison
runs also stayed below that change threshold.

### Mobile profile on Windows

In two 900-tick BMW races per track,
`GRID_MOBILE_PRESET=1` selected Baseline, lean v4 and Type2. Baseline
returns from `graphics::configure` before the atmospheric environment
light is installed. Disabling paired spectator coverage does not disable
the spectator cards. Both tracks reported populated billboards.

| Track | Billboards | Queue writes/frame, direct → F943 | Matching common tick samples |
| --- | ---: | ---: | ---: |
| Donington | 16,165 | 247.1 → 1.0 | 666 |
| Istanbul Park | 29,922 | 222.8 → 1.0 | 607 |

These are medians of one-second counters after dropping two initial
driving windows. Both final poses and velocities matched. The first
Donington control varied between 480 and 720 render rows. This checks
which paths are active, not throughput. A single queue write still has
GPU copies and a staging allocation. Measure sustained cost at fixed
resolution, refresh and comparable temperatures on the phone.

The fixed 1280×720 proxy repeat reported zero generated probes in all
four launches. Both circuits streamed cards using retained capacity.
Direct writes per frame were 246.9 and 241.6 respectively, versus 1.0
with staging. Peak scratch capacity was **8 MiB** on both circuits.
It reached that size during the plain loading phase: a 4 MiB buffer
was followed by a frame with 1,412 eligible copies at Donington and
688 at Istanbul. Later driving reports peaked at 2,896 and 2,005 KiB
of queued vertices per frame respectively. Scratch only grows. This
short mobile proxy cannot establish a safe smaller limit: the longer
Enhanced desktop Vulkan drives included a frame with 8,218 KiB queued.
Queued vertices are counted before checking for GPU allocations and
alignment. They do not measure physical memory traffic.

The [F987 phone pair](../log/F0987.md) on an earlier lean build
found 44 FPS median in both arms on Adreno 740. The single run per
arm and the different build limit its use here. For fresh phone
comparisons, verify the installed APK digest and device on both sides
of each run, fix render rows and refresh, check OS thermal status as
well as the in-game governor and compare the same lean switches.
The byte stream still has to reach GPU memory. Count the transfer bytes
and copies in addition to the queue calls.

On the frozen v4 build, `perf_test version=1 event=apply` prints only
the lean switches. `frame_stats perf_test=` also includes
`,mipskip2_1024+1_0` from texture upload. Check both fields, the actual
render and screen sizes and an unchanged camera throughout the timed
window. For each report reconstruct elapsed ticks from its frame count,
mean frame time and simulation rate. Check the sequence against periodic
`drive_sample` positions and velocities. Use both ends of each interval
to pair the same race section (within 15 ticks, 60–65 ticks/s and 250 ms
of corrected elapsed time). The 120-call upload and card counters have
their own boundaries; report them over whole groups, not as if they were
measurements of those paired seconds.

## How to decide

- Build the reference and candidate with the same locked toolchain. Use a single switchable binary when practical. Keep temporary probes, captures, original data and raw logs outside Git. Record revisions, settings, power, thermal state, background load and whether GPU timing is enabled. Run timing separately from compilation and capture.
- Use arm64 release, Rust 1.99.0, Bevy 0.19.1, wgpu 29.0.4, macOS 15.7.7 and AC power for the original M4 comparison. Start a BMW 320si in slot 12 in [Donington](../settings/race.ini) and [Istanbul Park](../settings/race-istanbul.ini) with autopilot, muted audio, fullscreen, FIFO, latency 2 and Spatial. Use isolated data directories and verify the actual input and output extents in the log.
- Run 1,620 ticks and select stats windows whose latest input tick lies in [500, 1620). Require completion, matching player pose, 11 opponents, focus and valid GPU samples. Compute FPS from total frames divided by total window time per run. Report individual paired deltas. Reverse order between pairs. Compare A, B and A+B against a shared control for interacting changes.
- For scheduling studies correlate simulation tick, main frame ID, view, submission and drawable ID. Use monotonic CPU timestamps, GPU spans and actual presentation times separately. Report p50/p95/p99, intervals over budget and missing samples. The original probes are local diagnostics. Ordinary frame stats cannot reproduce the native-clock columns.
- For visual checks use deterministic captures at matched ticks with the HUD hidden. Inspect moving edges, occlusion, smoke, headlight and shadow transitions. A virtual render clock cannot measure FPS. Check cold and warm runs, a sustained race and a second backend before generalizing.
- For a new rendering path, use at least three valid pairs per circuit. Accept repeatable gains in FPS, CPU cost, GPU cost or slow-frame frequency and latency. Measure the other costs too. Check for work moved outside the timed interval, waits shifted to another thread and increased queue latency. Reject repeatable regressions on either track and visible losses. Repeat noisy results with more pairs. Report memory or allocation improvements separately. Keep fixes for demonstrated stalls distinct from throughput wins. Roll back the individual experiment if correctness fails.
