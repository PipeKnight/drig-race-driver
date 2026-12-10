# L03 nightly soak: frame rate, Le Mans 24 and the timeline material rewrite

7 December 2026, Claude Code (F1183). Analysis of the frame-rate problems in
the L03 nightly soak (`local/build-gate/nightly-l03-20261204/summary.md` in the fervent-edison
worktree, revision 17405bda, two jobs at once) and a single-instance re-measurement on main
ff3a9d95 (G444) under `build_lock.ps1 -Gpu -Exclusive`.

Machine: Intel i7-12700, NVIDIA RTX 4070, Windows 11, Vulkan, Bevy 0.19.1, release profile,
1280x800 window, `present_mode = auto_no_vsync`. Evidence: `local/perf-l03/` in the
mystifying-mccarthy worktree (matrix `m1-*`, profiles `p1-*`/`p2-*`, fix A/B `x1-*`).

## 1. Single-instance matrix on ff3a9d95

`tools/frame_split_smoke.ps1` per scenario, 12000 ticks (about 190 one-second windows), summarised
by `local/perf-l03/fs.py`. FPS is frame-weighted; 1 % low is the 1st percentile of window FPS.

| scenario | FPS | 1 % low | 0.1 % low | worst frame | render thread per frame |
|---|---:|---:|---:|---:|---:|
| le-mans-24 (Le Mans 24 Hours, timeline clock running) | 19.3 | 20 | 20 | 147 ms | 52–93 ms |
| race-le-mans (Circuit de la Sarthe, frozen clock) | 79.1 | 60.6 | 50 | 22 ms | 11.4–12.4 ms |
| race (Donington) | 91.9 | 62.5 | 50 | 36 ms | 10.0–10.5 ms |
| race-istanbul | 101.8 | 80 | 71 | 26 ms | 8.7–9.9 ms |
| practice | 126.6 | 111 | 87 | 17 ms | 7.2 ms |
| drift-gp | 123.2 | 105 | 87 | 14 ms | 7.5 ms |
| drift-battle | 88.2 | 55.6 | 50 | 27 ms | 10.1 ms |
| body-contacts | 118.2 | 95.2 | 80 | 18 ms | 7.8 ms |

The render thread (`render_ms`) sets the frame time in every scenario: the main schedule takes
3–7 ms and runs in parallel with it. A first race-istanbul run gave 62 FPS while another session
was finishing on the GPU; the repeat under the exclusive lock gave 101.8.

## 2. Why Le Mans 24 is slow

Le Mans 24 runs at 19–21 FPS against 79 FPS for an ordinary race on the same circuit. The extra
40–80 ms per frame is all in the render thread's `r_meshes` (prepare) phase, 25–55 ms against
1.2 ms.

Cause (confirmed by span profiles `p1-le-mans-24` vs `p1-race-le-mans`, `spandiff.py`): the 24
Hours event advances `LeMansEvent.time_of_day` every tick. `timeline_lighting::follow` then
writes every timeline-lit material through `Assets::get_mut`/`iter_mut`. Each write marks the
asset Modified, and the next frame Bevy re-runs `prepare_erased_assets` and
`prepare_material_bind_groups` for it, even when the values are equal. Per frame on Le Mans 24:

| writer | materials | re-prepare cost per frame |
|---|---:|---:|
| `MappedLight` ornaments (`mapped_ornament::apply_timeline`) | 596 | 17–20 ms + 6.8 ms bind groups |
| `track_surface::Surface` infield | — | 2.4 ms |
| cloth `SourceColour` | — | 1.5 ms |
| crowd `Tint` (`crowd_billboards::follow_card_lighting`) | — | 0.6 ms |
| cockpit surface (`cockpit/surface.rs`) | — | 0.5 ms |

Other per-frame differences: `calculate_bounds` with `AssetChanged<Mesh3d>` 4.3 ms (cause still
unknown), `drive_tick` +3.1 ms, `gpu_begin` +2.1 ms.

An ini with `time_limit` removed (`le-mans-24-noclock.ini`) still runs the clock, because the Le
Mans series supplies the race limit; that run (21.7 FPS) is not a frozen-clock control.
race-le-mans has a frozen clock and pays none of this.

The soak at 17405bda measured Le Mans 24 at 41 FPS with two jobs at once. G444 (ff3a9d95) added
more timeline writers (cockpit surface, packed-far timeline, crowd card lighting, decal source
light), which is why the fresh build is about twice as slow as the soak build.

## 3. Fix: shared timeline buffers for mapped ornaments and track surfaces

`MappedLight` keeps its per-material `Terms` uniform (binding 100). A new read-only storage
buffer at binding 113 (`TimelineLight`, one `ShaderBuffer` asset with a fixed handle) holds the
timeline sample that every mapped ornament shares: sun, direction, ambient, back, specular and
fog, with flags for which parts the timeline has set. The shader merges it over the
per-material terms (`timeline_terms()` in `mapped_ornament.wgsl`), with the same arithmetic as
`Terms::apply_timeline` on the CPU; a unit test compares the two for fog and phong combinations.

`timeline_lighting::follow` now writes this one buffer, and only when the sample changed. In
Bevy 0.19.1 `GpuShaderBuffer::prepare_asset` rewrites a buffer of the same size in place, so the
bind groups stay valid and no material is re-prepared.

Devices without a 9th storage buffer per stage or without binding 113 (the same budget as
dynamic AO; WebGL2 and small Android limits) strip the binding, compile without
`GRID_SHARED_TIMELINE` and keep the per-material path. The mechanism is the same for every
timeline track and layout: no track names are involved.

The track surface infield light uses the same pattern. `track_surface::Surface` gets a
read-only storage buffer at binding 113 (`SharedInfieldLight`, one `ShaderBuffer` with a fixed
handle): sun, back, ambient, direction, specular, specular direction and fog of the timeline
sample. `infield_terms()` in `track_surface.wgsl` reads it in place of the per-material infield
terms when the material has an infield texture (`infield_direction.w > 0`), and keeps the
material's own specular power. `set_infield_light` now writes a material only when its infield
weight crosses zero, which swaps the texture binding; the colour terms go to the shared buffer,
only when they change. The surface gate counts one more storage slot when dynamic AO is on,
because the AO volumes already use one. Unit tests compare the shared merge with the old
per-material write (`shared_infield_tests`).

The scripted lap on Le Mans 24 wrecks the car at tick 7390 (`drive_post_race
command=RetireAndExit stage=Confirm(RetireRace, Wreck)`), so `frame_split_smoke` reports `no
drive_script_complete` for that scenario with every build. That is the drive script, not a
crash; the 130–250 one-second windows before the retirement are still valid samples.

## 4. Before and after

Three builds of the same source on the same machine, each run twice per scenario in the order
b m a a m b (`local/perf-l03/fix_ab3.ps1`, one `-Gpu -Exclusive` hold, 7 December 2026 19:26–20:24):

- **b**: main ff3a9d95, `target/release/grid-app.exe` (hash prefix EFBD903B1C84);
- **m**: mapped-ornament buffer only (253D580AB5D2);
- **a**: mapped-ornament and track-surface buffers, the change committed with this document.

Runs `x3<build><n>-<scenario>`. Between about 19:47 and 20:13 the presentation was paced at
60 Hz regardless of build: windows with `avg_ms` 16.67 while the render thread worked 9–11 ms
(`outside_ms` was waiting), on b, m and a runs alike (`capped60` below). The cause is outside
the app (display or compositor pacing; `present_mode=AutoNoVsync` was logged on every run). The
render-thread time is not affected by that pace, so the comparison uses it, and FPS only for
uncapped runs.

| scenario | build | FPS (frame-weighted) | 1 % low | median window p99 | render thread, median | capped windows |
|---|---|---:|---:|---:|---:|---:|
| Le Mans 24 (`le-mans-24.ini`, 12000 ticks, clock running) | b | 20.9 / 22.0 | 20 / 20 | 63–64 ms | 55.0 / 59.6 ms | 8 / 0 |
| | m | 49.4 / 44.1 | 30 / 30 | 24–38 ms | 21.1 / 24.3 ms | 1 / 0 |
| | a | **50.2 / 50.0** | **40 / 40** | **23.6 ms** | **20.4 / 20.3 ms** | 0 / 0 |
| race-istanbul (no timeline) | b | 100.5 (uncapped run) | 80 | 11.4 ms | 9.3 / 10.4 ms | 0 / 179 |
| | a | capped | — | — | 9.3 / 9.7 ms | 190 / 186 |
| race-le-mans (frozen clock) | b | 78.1 (b6) | 55.6 | 14.1 ms | 11.5 / 10.7 ms | 83 / 53 |
| | m | 83.3 (m5) | 57.1 | 13.4 ms | 10.4 / 10.5 ms | 138 / 29 |
| | a | capped | — | — | 10.2 / 10.3 ms | 191 / 188 |

On Le Mans 24 the render thread falls from 55–60 ms to 20.3 ms per frame, and the frame rate
rises from 17–22 FPS to 47–50 FPS (uncapped; median window 47 FPS, frame-weighted 50 FPS). The
surface buffer adds 1–4 ms to the ornament buffer's gain. On race-istanbul and race-le-mans the
render thread is unchanged within run-to-run noise (9.3–10.5 ms in all three builds), so the
fix costs nothing where the clock does not move.

The lm24 FAIL verdict of `frame_split_smoke` on every run is the scripted wreck described in
section 3, not a crash.

**Image identity.** Graphics-audit frames of the Le Mans route (`--scene reference
--graphics-audit-points 6`, 1280x720, 20 frames each) at two times of day set by `GRID_SKY_HOUR`
(15 and 21, `x3-cap-{b,a}-h{15,21}`), compared with `tools/image_ab_compare.ps1`: build a against build b changes
0 of 19 frames at both hours (`max_changed=0.0000`, `x3-cmp-h15`, `x3-cmp-h21`). Build a at
15:00 against build a at 21:00 changes 19 of 19 frames (`max_changed=0.9996`, `x3-cmp-hours`),
so the lighting still follows the timeline. Build a logs `shared_timeline=true` and
`shared_infield=true` in both captures.

**Remaining gap on Le Mans 24** (build a, `x3a3`/`x3a4` against `x3a3-race-le-mans`, render
stages, median ms per frame): `r_meshes` 6.8 against 1.1, `r_bind` 3.0 against 0.8,
`r_prepare` 2.5 against 1.0, `r_queue` 0.5 against 0.1, `r_encode` 5.8 against 5.0. GPU time
is the same (4.1–4.3 ms), and the main schedule is 8.6 against 6.0 ms. About 9.7 of the 10.2 ms
difference is still asset re-preparation driven by the clock (section 5).

## 5. Ranked bottlenecks (render thread, Le Mans 24 unless stated)

After the fix, the Le Mans 24 render thread takes 20.3 ms per frame against 10.2 ms on race-le-mans (section 4). To reach 100 FPS, both the render thread and the main schedule must fit in 10 ms.

Sources and limits:
- Per-system costs come from the span profiles of main (`local/perf-l03/p1-le-mans-24`, `p1-race-le-mans`, `--features profile`, `GRID_PROFILE_SECONDS=15`). They are compared with `local/perf-l03/spandiff.py` (exclusive ms per main frame, A minus B).
- They were measured before the fix. The rows the fix removed (`MappedLight` 14.2 ms, `Surface` 1.7 ms, most of the 4.6 ms of bind groups) are left out.
- A profile of the fixed build was queued but not run: the build lock queue was over an hour long. Row 1 below therefore rests on the pre-fix profile, and the attribution of the remaining `r_meshes` time is open.

| rank | bottleneck | cost (ms per frame) | evidence | fix | risk | expected gain |
|---:|---|---:|---|---|---|---|
| 1 | Other timeline materials still rewritten every frame while the clock runs (details below) | 2.1 of prepare, plus their share of `prepare_material_bind_groups` (about 1) | `p1-le-mans-24`, per-material `prepare_erased_assets` spans | **Done (F1191)** for cloth, cockpit, decals, crowd and fog: one shared uniform buffer per family, written only on a change | Low: matched captures 0 of 18 frames changed | Measured: Le Mans 24 render 22.4 to 18.6–20.0 ms, 42.5 to 47–51 FPS |
| 2 | Remaining `r_meshes` gap: 6.8 against 1.1 ms after the fix. Pre-fix profile candidates (A minus B): `prepared_mesh_producer` +0.7, `write_current_input_buffers` +0.55, `collect_meshes_for_gpu_building` +0.26, `AssetChanged<Mesh3d>` entity scan +0.17 | up to 5.7 | `x3a3`/`x3a4` against `x3a3-race-le-mans`, stage medians | Profile the fixed build first. Then find which meshes change every frame (cloth flags and wreck debris change on both tracks, so the clock or the 24-hour layout is the suspect) | Unknown until profiled | Up to 5 ms render |
| 3 | `calculate_bounds`: `AssetChanged<Mesh3d>` `Aabb` par_for_each on the main schedule | 3.3 (0.16 on race-le-mans) | spandiff `p1` | Same mesh churn as rank 2; if the meshes must change, keep a per-mesh bound and skip unchanged AABBs | Low | 3 ms main; main 8.6 to about 5.5 ms |
| 4 | `drive_tick` | 2.3 against 0.4 | spandiff `p1` | The 24-hour grid runs more cars; profile `drive_tick` children (AI, contacts) before touching it. Physics and the damage model stay as they are | Medium | Up to 1.9 ms main |
| 5 | Layout size: `write_binned_instance_buffers` (AlphaMask, Shadow, Opaque) +1.4, `specialize_shadows` and `queue_shadows` +0.7, `queue_material_meshes` +0.4, `r_encode` 5.8 against 5.0 | about 3 | spandiff `p1`, x3 stage medians | More draws and shadow casters on the 24-hour layout: shadow-caster culling by distance, merging static draws (the existing packed-far path), no visible change allowed | Medium: visible-artefact checks needed | 1–2 ms render |
| 6 | `frame_split::gpu_begin` | 1.8 against 0.4 | spandiff `p1` | Wait for a free surface texture; with the CPU stages fixed it may shrink by itself. Re-measure after ranks 1–3 | — | Unknown |

Rank 1, the writers and their profile cost:
- cloth `SourceColour` (`route_cloth_cache::colour::apply_timeline`, iter_mut): 0.96;
- cockpit `SurfaceExtension` (`cockpit/surface.rs`, light uniform 101): 0.39;
- crowd `Tint` (`crowd_billboards::follow_card_lighting`): 0.37;
- ground `CoverFacing`: 0.13;
- foundation `RawPass` (`foundation_backing::apply_timeline`): 0.11;
- sky: 0.11;
- `StandardMaterial` (`ambient_main::apply_fog`): 0.12;
- less than 0.1 each: the car finish overlay (`car_reflection_overlay::update_finish_light`) and the packed-far `PackedTimeline` (`prepare_light`).

F1191 moved cloth, cockpit, track decals, crowd and fog to shared uniform buffers (`timeline_lighting::shared_uniform`). `CoverFacing`, `RawPass`, sky, the finish overlay and `PackedTimeline` (0.11–0.13 ms each, less than 0.1 for the last two) still write per material. After the change, Le Mans 24 `r_meshes` is 5.4–5.8 ms against 1.2–1.3 ms on race-le-mans (runs `x4a2`, `x4a3`), so about 4.3 ms of rank 2 remains.

**Reaching 100–120 FPS on Le Mans 24.**
- Ranks 1 and 2 are needed to bring the render thread from 20.3 ms to about 10 ms.
- Ranks 3 and 4 keep the main schedule under 10 ms. It is 8.6 ms now and becomes the limit as soon as the render thread gets there.
- 120 FPS also needs rank 5.
- race-le-mans (78–83 FPS, render 10.2–11.5 ms) and Donington (92 FPS) are limited by the same layout and present costs (ranks 5 and 6); race-istanbul already runs at about 100 FPS.

**Not covered.**
- The F1146 memory class: Le Mans runs at 4.4–5.2 GB, over the 4096 MB soak cap of that time. The owner raised the cap to 6144 MB on 2026-12-08, so these runs now pass it.
  - Before F1190 the perf logs carried no process-memory figure. Each `frame_stats` window now ends with `ws_mb` and `priv_mb` (docs/PERFORMANCE.md, "Process counters per window"); the first readings are in that entry.
  - Attribution per asset family is deferred by the owner until after the FPS rows 173–175 (docs/OWNER_QUEUE.md Q35).
- The 60 Hz presentation pace seen between 19:47 and 20:13 (section 4) came from outside the app. Uncapped runs before and after it show none.

## 6. Enhanced: authored lamp, window and cabin optics (backlog row 181)

After F1233 made Enhanced the ordinary desktop look, Le Mans 24 dropped to 5–6 FPS, with `r_bind` at 106–127 ms. A span profile of the Enhanced build (`local/perf-l03/p4-lm24`) put 49.9 ms per frame in `write_material_bind_group_buffers` and 5.1 ms in `prepare_erased_assets` for the authored vehicle optics (`lamp_linear_trial`). Their sync wrote the live timeline light, and the cabin's timeline fog, into every material on every frame.

The fix moves these values into one shared texture that is updated in place, as F1243 did for the finish overlays. Timeline materials carry a constant marker instead. On `lm24-clock12k` under Enhanced, FPS goes from 4.5–4.9 to 37.7–38.2 and `r_bind` from 119–130 ms to 2.3–2.4 ms, with no visible change (see the log entry for this fix).

race-le-mans under Enhanced (41 FPS) is limited by the GPU instead: `r_submit` is 11.7 ms there against 0.6 ms under Baseline. That remainder is the cost of Enhanced's GPU passes, not of bind groups.

## 7. Driver bodies and the remaining per-frame rebounds (backlog row 173)

After F1249, `perf_rebounded` on `lm24-clock12k` still showed about 77 unnamed entities (about 63.6k vertices) rebounded per frame. Naming each after its nearest named ancestor showed they were the opponents' authored driver parts (`unnamed<driver/carN+marked>`, five parts of about 4,213 vertices per car).

`exterior_driver::body::update` rebuilt every driver `Body` material from the live scene inputs. While the timeline clock runs, Bevy then marks every mesh that draws a changed material, and `calculate_bounds` recomputes its `Aabb`.

The fix moves these inputs into one shared texture that is updated in place, as F1243 and F1249 did (F1271). The driver rebounds drop to 0.7–2.5 entities per frame, `r_meshes` by about 0.3 ms, with 0 changed frames.

The last per-frame material writes came from night emission. `object_materials::update_night_emissive` rewrites the 28 night-emissive `StandardMaterial`s, and `mapped_ornament::sync_night_emission` copies them into the 27 mapped materials, whenever the emissive time moves by 1e-3 or more. That happens every frame under an accelerated clock, and about once a second at dusk in a race. On `lm24-clock12k` all 1,243 night draws use the mapped copies, so each write marked 380–970 meshes for re-extraction and bounds.

The fix (F1282):
- A mapped copy of a night-emissive source keeps the colour without the time factor.
- One shared timeline float carries `unit * max(time, 0)`.
- The shader multiplies the two in the same order as the CPU did, so the result is bit-exact.
- The copy is then never modified again.
- Copies that cannot use the shared path keep the CPU sync: no shared timeline, no emissive texture, a depth map, or a second UV channel.

During the night ramp, the mapped materials modified per frame drop from 15–24 to 0, and `r_meshes` falls from 2.9–3.1 to 2.2–2.3 ms. Captures at 15:00, 21:00 and 23:00 show 0 changed frames.

After this, Le Mans 24 `r_meshes` is 2.2 ms against 1.6 ms on race-le-mans. The remaining gap is layout size, which is rank 5 and backlog row 174.

## 8. Le Mans 24 `drive_tick`: the track's prop pieces (backlog row 174)

`GRID_PERF_TIMING=1` already splits the simulation tick into stages. It does so in every `perf_timing` line of the A/B runs. The figures below come from the base arms of F1282's runs `x28b1-lm24-clock12k` and `x28b1-race-le-mans`, at 12,000 ticks each.

| stage, ms per tick | Le Mans 24 | race-le-mans | difference |
|---|---|---|---|
| `DriveTick` (whole tick) | 1.465 | 1.070 | +0.40 |
| `WorldTick` | 1.442 | 0.912 | +0.53 |
| `PieceContacts` | 0.121 | 0.013 | +0.11 |
| `Continuous` (prop phase 2) | 0.130 | 0.024 | +0.11 |
| `WorldAdvance` (solver, without the contact provider) | 0.223 | 0.112 | +0.11 |
| `Commit` (with `PropCommit` 0.056 against 0.007 and `LiftSunk` 0.050 against 0.002) | 0.239 | 0.142 | +0.10 |
| `VehicleStage` | 0.483 | 0.407 | +0.08 |
| `IslandFrame`, summed per tick | 0.163 | 0.081 | +0.08 |
| `WorldClone` | 0.050 | 0.014 | +0.04 |

- The world holds 104 pieces on Le Mans 24 against 1.9 on race-le-mans: 120 bodies against 14, with 97.7 of them asleep on average.
- The tick runs 1.76 times per rendered frame on Le Mans 24 and 1.59 times on race-le-mans. That gives 2.58 ms per frame against 1.70 ms, a gap of about 0.9 ms. The 2.3 against 0.4 ms in §5 was measured before F1191 to F1282, at a lower frame rate.
- Interpretation:
  - The gap is the per-tick cost of the track's mostly sleeping prop pieces, spread over several stages of about 0.1 ms each.
  - The contact collection already skips sleeping pairs (`dynamic_props::contacts`). What remains is per-piece work that runs whether a piece sleeps or not: the continuous phase, the sunk-piece lift, the prop and world copies, and plain island frames (38.6k against 330 per run).
  - None of it is car or AI cost.
- Any fix lives in `grid-tools` (the full prepush tier, with the identity check). It must leave every result unchanged. The damage model stays as it is.
- Do not sample the windowed `grid-app` with `tools/sample_profile.py`. A 6,000-tick Le Mans 24 run under the sampler did not finish in 40 minutes, and the build lock killed it. For a call-level profile, use the headless `grid-opponent-race` with props (docs/PERFORMANCE.md).
