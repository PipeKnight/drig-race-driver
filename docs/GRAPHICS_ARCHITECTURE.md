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

### 3. Shorten the CPU dependency before submission

In the earlier FIFO study [PendingCommandBuffers::take](../third_party/bevy_render/src/renderer/render_context.rs) occupied about 4.86 ms on each circuit. The queue call took 0.61 ms, including the native commits. The render context already finishes multiple deferred encoders in parallel and preserves order. Its remaining encoder list is drained separately. A slow encoder or a long serial tail can determine the join time.

- Record encoder ID, pass family, item count, ready time, finish start/end, worker, join time and submission position. Count state changes per encoder. Correlate with GPU idle gaps. Use bounded buffers and flush after the run.
- If one encoder dominates, start finishing independent shadow commands while the main view is still being recorded. Preserve resource dependencies, transitions, query resets and submit order. Avoid splitting passes that would introduce extra attachment stores.
- Reject a shorter finish that simply lengthens acquisition or worsens display p99. Keep unrelated compute work parallel. Do not move surface creation off the main thread.

### 4. Queue visible world batches once per view

In an older isolation test on `62617f14`, removing rival opaque geometry barely moved FPS. Removing world geometry and its casters improved FPS by roughly 18–21% while changing depth and overdraw. This cannot predict the gain from culling. On Donington, removing most environment casters dropped shadow groups from 201.5 to 15 but FPS only went from 33.62 to 34.06.

Build immutable draw ranges by material and visibility cell at route load. Cull cells conservatively before queueing items. Keep independent visibility sets for the main camera and each shadow cascade. A hidden object can still cast a visible shadow. Separate breakable props, animated trees and damage. Invalidate bounds on motion or destruction. Test camera cuts, mirrors, distant fences and low sun before considering depth caching. Monitor submitted triangles, overdraw and CPU queue time together. Leave opponent LOD thresholds intact.

### 5. Acquire the drawable later only if the trace warrants it

Prototype preparing offscreen scene commands before acquiring the output. Require a view generation and an extent check before reconstruction and UI. Invalidate on resize, lost surfaces, minimize, restore or monitor change. Limit queued work and retain the current acquire path as a fallback. Reject if input-to-display latency rises, even with faster frame production. Revisit the scheduler only if earlier steps expose real GPU starvation.

## How to decide

- Build the reference and candidate with the same locked toolchain. Use a single switchable binary when practical. Keep temporary probes, captures, original data and raw logs outside Git. Record revisions, settings, power, thermal state, background load and whether GPU timing is enabled. Run timing separately from compilation and capture.
- Use arm64 release, Rust 1.99.0, Bevy 0.19.1, wgpu 29.0.4, macOS 15.7.7 and AC power for the original M4 comparison. Start a BMW 320si in slot 12 in [Donington](../settings/race.ini) and [Istanbul Park](../settings/race-istanbul.ini) with autopilot, muted audio, fullscreen, FIFO, latency 2 and Spatial. Use isolated data directories and verify the actual input and output extents in the log.
- Run 1,620 ticks and select stats windows whose latest input tick lies in [500, 1620). Require completion, matching player pose, 11 opponents, focus and valid GPU samples. Compute FPS from total frames divided by total window time per run. Report individual paired deltas. Reverse order between pairs. Compare A, B and A+B against a shared control for interacting changes.
- For scheduling studies correlate simulation tick, main frame ID, view, submission and drawable ID. Use monotonic CPU timestamps, GPU spans and actual presentation times separately. Report p50/p95/p99, intervals over budget and missing samples. The original probes are local diagnostics. Ordinary frame stats cannot reproduce the native-clock columns.
- For visual checks use deterministic captures at matched ticks with the HUD hidden. Inspect moving edges, occlusion, smoke, headlight and shadow transitions. A virtual render clock cannot measure FPS. Check cold and warm runs, a sustained race and a second backend before generalizing.
- For a new rendering path, require at least three valid pairs per circuit, repeatable savings of 0.5 ms or more on the critical path of the affected track, no repeatable slowdown on the other, no worse display tails or visible difference. Repeat noisy results with more pairs. Report memory or allocation improvements separately. Keep fixes for demonstrated stalls distinct from throughput wins. Roll back the individual experiment if correctness fails.
