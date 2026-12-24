# Pipeline warm-up: objects missing while their pipeline compiles (row 113)

Status: 2026-11-03, Claude Code (session nervous-chaplygin). Owner's report on prototype
170678e6ce36 (Washington race start): the frame sometimes seemed to blink. The owner was unsure
whether object updates were responsible. Port: `crates/grid-app/src/pipeline_warmup.rs`.

## 1. Mechanism

- A window renders with Bevy's default background pipeline compilation. Offscreen captures used
  synchronous compilation (`capture_pipeline_compilation synchronous=true`), so no capture could
  show this. `GRID_CAPTURE_ASYNC_PIPELINES=1` now keeps background compilation in a capture.
- Bevy makes a render pipeline the first time a draw needs its key. While the pipeline compiles,
  `SetItemPipeline` returns `Skip`, so every draw that uses it is missing from the frame
  (bevy_render 0.19.1 `render_phase/mod.rs`).
- Keys first needed mid-race (`GRID_PIPELINE_TRACE=1`: one `pipeline_new` line per pipeline with
  its label and key defines, `pipeline_ready` with the frames it waited). Washington route 0, race
  start, autopilot, 960x540, background compilation, exe 895cf8fb380f/d5f99f5fe73d:
  - the fades' `VISIBILITY_RANGE_DITHER` variants of the opaque, masked, alpha-to-coverage and
    blended mesh pipelines (F703 ornaments, F708 cars and drivers). A fade inserts the range on
    both levels, so the whole object disappears until the variant is ready;
  - masked depth-prepass variants (`pbr_prepass_pipeline` with `MAY_DISCARD`), among them the
    shadow-cascade ones (`VIEW_PROJECTION_ORTHOGRAPHIC`) of masked meshes with a second UV set;
  - plain variants of materials first seen later, the tyre smoke passes, the F713 shadow proxy.
  - 60 s run (`t60.log`): 19 new pipelines after the start, at render frames 271–2966. Most were
    ready after 1 frame on this PC, but the two opaque dither variants created at frame 870 (kind
    216 changing level at 27 m, about 680 px across) waited 16 and 23 frames: that object was
    missing for 0.3–0.4 s. How long a compile takes depends on the machine and its load, so on
    the owner's PC during play every first use can be such a gap.
- The start itself: the 3D scene is absent for the first frames (clear colour and HUD only; all
  66 start pipelines are ready by render frame 15, the scene shows from capture frame 36), then
  appears at once. No repeated whole-frame blink was found in offscreen captures of ticks 1–900
  (`blinks.py`: frames that differ from both neighbours while the neighbours agree).
- Ruled out for the owner's settings (`render_height = native`): render-scale target changes
  (F642 `Auto` is the Android/macOS default only). GPU occlusion culling is not enabled (its
  pipelines are compiled but no camera has `OcclusionCulling`). No exposure adaptation in the
  baseline grade. Not checked: the interactive window's presentation (`auto_no_vsync`).

## 2. Warm-up (port, all tracks, desktop and Android)

`pipeline_warmup::Warmup`, once per process (one race per process: the menu supervises a race
process; Android relaunches the activity). From the first frame with a viewer camera and a mesh:

1. A black full-screen UI node covers the viewer camera (`GlobalZIndex(i32::MAX)`).
2. Plain: every `Mesh3d` gets `NoFrustumCulling` (also honoured by the shadow cascades and, since
   F740, by `shadow_cull`), every
   hidden mesh and hidden parent (`Visibility::Hidden`, not UI) is shown, and
   `ornament_lod::select` draws every ornament level as a caster.
3. When the cache has had no new or waiting pipeline for 8 frames: Dither. Every mesh that a fade
   can reach in play (`pipeline_warmup::Fades`: ornament levels, a car's level batches and loose
   parts, drivers) also gets the step-0 fade range (`fade_range(false, 0)`: drawn whole, dither
   variant) and every shadow-level ornament part a step-0 shadow proxy (`shadow_proxies`). Until
   row 393 every mesh got the range, which compiled dither variants of track, crowd and sky
   materials that never fade (section 2.10).
4. Quiet again: everything is undone. Ranges the warm-up added are removed unless a fade replaced
   them. Each shown entity gets back the visibility its own system last set: a change by another
   system during the warm-up is recorded through change detection.
5. Quiet a third time (the removed ranges re-specialize): the cover lifts.

**What bounds it (row 622, F1775).** Progress, not frames: the cover stays as long as pipelines finish. When none
has finished for 30 s while some wait, those count as never finishing and no longer hold any
phase (`pipeline_warmup event=stalled … waiting=N`); pipelines requested later still do. A last limit
of 10 minutes ends a warm-up whose pipelines never stop coming. A frame counts at most 1 s towards
both, so a blocked frame or a sleeping PC is not a stall. Until then the bound was 900 frames: on a
loaded PC with an empty driver cache they passed in 112 s with pipelines still compiling, and the
race ran for 70 s without its track. Repeated on one processor core: 73 of 467 waiting at the lift,
the last one ready 1,002 frames later.

A warm-up that still compiles after 5 s says how far it is, in a line under "Loading" (`Warmup::compiling`,
`transition::preparing`: "Preparing graphics for the first start: 312 of 584"; the total grows when a later
phase requests more). Quicker starts look as before. The line is DRIG's own: the original has no bar or
counter there, only the text and the turning circle.

**The cover itself (row 637, F1795).** It needs two pipelines before anything is visible: the interface's
(it draws the black cover and "Loading" onto the camera's image) and the window's blit (`upscaling`, which only
clears the window to the clear colour while its pipeline is missing). Both are now made in the first frame that
can make them, on the render thread, before the scene's hundreds: `block_on_render_pipeline` compiles an awaited
pipeline there and then instead of waiting for its background task or returning with the error of a shader that
is not loaded yet, `upscaling` asks again each frame until its pipeline is ready, and `blit_prewarm::prewarm_ui`
does the same for the interface (log line `ui_prewarm`). Before that, a slow first start showed the bare clear
colour for up to 80 s, because a failed pipeline is queued again among the others, which have no order.
Should the window's pipeline still be missing in a frame, `upscaling` clears to black instead of the scene's
clear colour, so that frame looks like the cover.

A pipeline that can never compile keeps the cache from going quiet, so such a warm-up lasts 30 s longer. Before row 350 this happened in every scene without cars (the render smoke, the
scene viewer): the crowd pair passes (`crowd_pairs.wgsl`) import
`grid_app::encoded_lamp_attachments`, which was registered only by the car lamp, decal and
windscreen installers, and their two pipelines stayed waiting for the whole run. Every shader
that imports that module now registers it itself (`encoded_lamp_owner::register_attachments`).
Offscreen capture budgets leave out the warm-up time up to the 10 minutes
(`Warmup::bounded`): there the warm-up bounds itself, while time after the limit
counts again and a hang that stops frames meets the caller's own deadline.

The main world reads the render world's cache through a shared counter (`count` in
`RenderSystems::Cleanup`). `GRID_PIPELINE_WARMUP=0` skips the warm-up (comparison runs).

In window runs the race start waits for the warm-up: the first drive tick, and with it the
countdown, runs only once the phase is Done (`StartHold`, F889, at most 40,000 fixed steps, just over the 10 minutes; it was 1800 until a cold
driver cache made Le Mans 24 hit it, F1446, then 10,800), so a slow PC
never compiles warm-up pipelines after GO. Before, the countdown started at once and its first
seconds passed under the cover; in a slow derby trace run the warm-up ended after GO (F884). One
line `drive_start_hold event=released held_steps=N reason=warmup_done|limit|ticking` is logged.
`GRID_START_AFTER_WARMUP=0` starts at once as before. `StartHold` is window-only.

Offscreen **`GRID_CINE`** sequences have a separate clock. `cine::pace` sets the manual
frame duration to zero until the warm-up is done, the static environment cameras have
restored shadows and any diagnostic reflection cube is ready. This also covers the
standalone probe pass with `GRID_PIPELINE_WARMUP=0`. Rendering continues, but the
script and wind do not advance. `cine::shoot` skips zero-duration frames, including
the frame that removes the cover in `PostUpdate`. The next frame takes the requested
camera speed step. This preserves early shot windows instead of dropping their first
seconds. Headless input checks and ordinary still captures use their own clocks.

Not covered: car levels hidden through `car_batch::hidden_layer()` and their demoted meshes (the
levels the other cars show at the start share their materials and layouts), meshes spawned
after the warm-up, and entities whose `Mesh3d` handle has no asset under the cover (nothing to
queue, so no pipeline; section 2.6).

### 2.1 Shadow variants built mid-race (row 115, F740)

In the owner's retest after F726 (prototype e66e1c24963c), individual objects still blinked
occasionally as the player approached them.

- Trace [V] (`GRID_PIPELINE_TRACE=1`, silent autopilot windows at 2560 × 1369, 120 s, Washington,
  Spa, Shibuya and Le Mans): after the warm-up, 3 to 6 new pipelines per run, each waiting 1 to 2
  frames. They are the first tyre smoke's two passes, the reduced alpha-blend pass, and cascade
  (orthographic) depth prepasses of masked materials.
- The trace now names each new pipeline's users (`pipeline_user`): the late shadow variants
  belonged to trees (`trees/!f`, level 0, casting from the shadow layer) and to their fade proxies
  (F713). Two of them were also the variants F726 could not place.
- Why the warm-up missed them [V]: `shadow_cull` (docs/PERFORMANCE.md "Sun shadow cost") drops
  casters from each cascade by geometry after Bevy's own check, and it ignored `NoFrustumCulling`.
  The warm-up census (`pipeline_census`) on Washington: 4910 casters, all unculled, but only 219
  in the cascades. So a tree's shadow variant, or its proxy's, was built the first time it entered
  a cascade while the car approached it, and that shadow was not drawn until the compile finished.
  On this PC that was 1 frame; on a slower compile it is longer. [I] This fits "rarely, while
  approaching them", but the owner's own sighting was not captured.
- Fix: `shadow_cull` keeps casters with `NoFrustumCulling`, as Bevy's lists do. After the
  warm-up only the skinned prop pieces stay unculled.
- After [V]: all casters are in the cascades during the warm-up, with a shadow pipeline (Washington
  4910/4910, Spa 6922, Shibuya 2382, Le Mans 14713), and no shadow variant is built after it on the
  four tracks. Left: the first tyre smoke and its reduced alpha-blend pass, 1 frame each (fixed in
  §2.2).
- Car levels behind `hidden_layer()` built no pipeline after the warm-up in these runs
  (11 opponents each).
- Test: `shadow_cull::tests::unculled_casters_stay_in_every_cascade`.

### 2.2 The first tyre smoke's pipelines

- [V] F740 traces, Washington and Spa: the 3 pipelines left after the warm-up were all the reduced
  smoke buffer's (F645, `smoke_reduced`): `tyre smoke depth reduction`, `tyre smoke compose` and
  `pbr_alpha_blend_mesh_pipeline reduced`, made on the first frame with smoke sprites (render frame
  685 and 666), mid-race.
- Cause: the source smoke pipelines were already warm. The five smoke groups are spawned at the
  start with an empty mesh, are visible and unculled, so the full-size replay draws them from the
  first frame. But the automatic replay (`smoke_boundary/live.rs`, every window and image view)
  queued the reduced buffer's pipelines only on a frame with sprites.
- Fix: `smoke_reduced::queue` queues, once each, the reduction (per multisampled depth), the
  composition (per view format and sample count) and the reduced variant of every source pipeline
  the replay owns. The automatic replay calls it on every frame, with or without sprites, so they
  compile while the cover is up. Shared for all cars, tracks and smoke variants: the full-size
  sources come from the empty groups, the reduced ones from those sources, and a resize changes
  only the target size, which is in no pipeline key (F742 rebinds a material, not a pipeline).
  Sprites mode (`--smoke-order sprites`) is research-only and not covered.
- Test: `smoke_reduced::tests::pipelines_are_queued_once_before_the_first_smoke` (fake queue: all
  three queued without sprites, nothing new on a repeat or a resize, an uncovered source keeps the
  full-size replay).
- After [V], F751: Washington and Spa build no pipeline after the warm-up (before: 3 each), with smoke on screen from the opponents' launch wheelspin.

### 2.3 Blit pre-warm: a camera first seen under the cover (item 6)

- [V] Profile builds with 1 s windows (`local/ab/hitchprof.ps1`, Donington race, `present_mode =
  auto_no_vsync`): the worst start frame sat in the window with `pipeline_warmup phase=Restore` and
  `water_probe capture=start`. One span covered it: Bevy's
  `bevy_core_pipeline::upscaling::prepare_view_upscaling_pipelines`. Enhanced, cold driver cache:
  82.6 ms/frame over 20 frames (1.65 s in one frame, frame max 1705 ms). Baseline, warm: 22.4
  ms/frame over 40 frames (the 943 ms frame).
- Cause: that system specializes a view's final blit (`BlitPipelineKey`: output format, blend,
  compositing space) on the first frame the key is new, then calls `block_on_render_pipeline`. The
  water probe's six faces (Rgba16Float image targets, spawned at Restore) are the first views with
  that output format. Their blit compile was queued behind the ~40 pipelines the Restore phase
  had just queued, and the render thread waited for all of them. A cold driver cache (first run of
  a new executable, which is what the owner gets with every new prototype) makes each compile
  slower.
- Fix: `blit_prewarm.rs` (render world, `Queue` set) specializes the blit for every possible
  target as soon as it exists, without waiting: every window surface view format and the view
  format of every image with `RENDER_ATTACHMENT` usage. It queues the replace blend and, where the
  adapter can blend the format, alpha blending, for the default compositing space and any space a
  camera uses. Depth and integer formats are skipped. The face images are made at scene build, so
  their blit compiles at loading. Specialization is cached by key, so the camera gets the same,
  already compiled pipeline later and the block returns at once. The image does not change: it
  uses the same pipeline, made earlier. This is shared for all tracks, cars, modes and image
  cameras (water probe, car reflections, cockpit mirror, render scale, offscreen captures),
  because the keys come from the targets that exist, not from a list. The first time it sees a
  format it prints `blit_prewarm format=F keys=N`.
- Test: `blit_prewarm::tests::colour_targets_get_replace_and_blend_keys_and_depth_or_integer_targets_none`.
- **DX12/FXC limit (Q63).** Requesting the key early does not guarantee
  completion before the 900-frame cap. In a Donington Enhanced window
  on the RTX 4070, all ten frame-1 blits were still pending at render
  frame 902, among 361 of 437 pipelines. Two stack samples after the
  probe cameras appeared found `prepare_view_upscaling_pipelines`
  parked in `block_on` for a pipeline task while eight workers were in
  `D3DCompile` on render pipelines. The trace cannot identify which
  blit key the caller awaited. See [the Q63 diagnosis](GRAPHICS_ARCHITECTURE.md#windows-and-android-measurement-notes-q63).
- Side effect found [V] (A/B `hy-*`, `local/ab/lift.py`; `pipeline_warmup phase=… ms=` now prints the
  time since the warm-up started): without the block, the ~23 probe-view pipelines the Restore
  phase queues (pbr opaque/blend variants for the Hdr, MSAA-off face views, their tonemapping and
  post-processing) compile in the background while frames render, about 5x slower than inside the
  blocked frame (the last one waited 56 frames, ~1 s, against 169 ms). The worst covered frame fell
  from 0.7-1.4 s to 68-94 ms, but the cover lifted 0.3-1 s later. [I] The rendering frames compete
  with the compile threads.
- Compile yield: while the cover is up and the cache has waiting pipelines, the render thread
  sleeps 20 ms after each frame (`Cleanup` set, after `count`; nothing is visible but the cover).
  Restore-to-lift returns to the baseline's or below (baseline 1.8-1.9 s, Enhanced 2.6-3.0 s
  against 3.1-3.3 s before), at a covered frame of 91-119 ms. 50 ms lifted no sooner and made the
  covered frames slower. `GRID_WARMUP_YIELD_MS` sets the pause (0 = off), `GRID_BLIT_PREWARM=0`
  skips the pre-warm (comparison runs). Test:
  `pipeline_warmup::tests::render_thread_yields_only_under_the_cover_while_pipelines_compile`.
- Result [V] (F848, same executable with both changes off vs on, warm): worst covered frame
  baseline 87-692 → 87-89 ms, Enhanced 364-549 → 105-114 ms; cover time unchanged (5.3-5.7 s and
  3.7-4.2 s); cold driver cache: 711/1292 ms → 92-113 ms. Play after the lift unchanged. Cover time
  depends strongly on how warm the driver's per-executable shader cache is (2-3 s for an executable
  run dozens of times, 5-10 s for a new one).

### 2.4 Persistent pipeline cache (F850 design, built in F1111 step 5)

Owner decision OWNER_QUEUE Q31. The vendored `bevy_render` keeps one process-wide
`wgpu::PipelineCache` on disk; it shortens the cover time of a first launch whose driver shader
cache is cold, and does not change the frame rate or the image.
- Code: `third_party/bevy_render/src/render_resource/drig_pipeline_cache.rs`, opened in
  `PipelineCache::new` and passed as `cache:` to the render and compute pipeline creation sites
  (third_party/README.md lists the changes to re-apply on a Bevy update). The game sets the folder
  in `texture_upload.rs` `render_creation()`: `<data dir>/pipeline-cache`; `GRID_PIPELINE_CACHE=0`
  switches it off, another value moves it.
- Support (wgpu 29.0.4): `Features::PIPELINE_CACHE` exists only on Vulkan (Windows, Linux,
  Android Vulkan). Metal, DX12 and GLES log `pipeline_cache status=unsupported` and run as before
  (macOS keeps its own system shader cache).
- File: `wgpu_pipeline_cache_vulkan_<vendor>_<device>.bin` (`wgpu::util::pipeline_cache_key`), with
  our header: magic `DRIGPC01`, payload length, FNV-1a hash of the payload, and an adapter
  fingerprint (backend, vendor, device, driver, driver info, name). A missing, truncated, damaged
  or foreign file is ignored (`status=missing|truncated|bad_magic|bad_length|bad_hash|other_adapter`),
  and wgpu itself creates the cache with `fallback: true` inside a validation error scope
  (`status=rejected` gives an empty cache). The startup line is
  `pipeline_cache status=... kb= ms= path=`.
- Save: after pipelines were built and none finished for 2 s, the cache data is written on a
  background thread to a temporary file and renamed (`pipeline_cache saved kb= pipelines= ms=`);
  it saves again whenever later pipelines finish.
- Check: `crates/grid-app/tests/pipeline_cache_file.rs` (GPU, prepush full tier) renders headless
  apps on Vulkan: no file → written, then loaded, then a garbage file and a flipped payload byte
  are rejected and a valid file is written again.
- Measured (Windows, RTX 4070 Vulkan, driver 621.47, Istanbul race smoke, 178 pipelines; F1111
  step 5 log entry). The NVIDIA driver keeps its own shader cache per executable, so a start of the
  same executable is warm without our file; each run below used a fresh copy of the exe:
  new exe, cache off: warm-up done at 6.1 s (6.1 s of frames before the countdown); new exe, cache
  file loaded: 2.4 s (2.0 s), the same as a driver-warm start (2.5 s); a damaged file (flipped
  byte, garbage) behaves like no file (5.9 and 6.4 s) and is rewritten. The file is 7.4 MB, loads
  in 13 ms and saves in about 20 ms on its own thread. Where the driver cache is cold (a new game
  build, a driver update, a cleared driver cache) the cover is about 3.6 s shorter; otherwise
  nothing changes. Android Vulkan and Linux use the same path; not measured there.

### 2.5 Cameras that are off until play needs them: the cockpit mirror (Mac dips, F923)

- [V] Owner's Mac log (M4, macOS 15.7.7, Donington BMW, revision 1ed1b05002e4, average 60+ fps):
  the three worst 1 s windows had one frame of 2315, 450 and 446 ms. Each time the worst render
  frame was all r_encode (2299, 438, 435 ms), and the per-camera split showed the mirror camera
  (order -1) as the first segment. The 2.3 s frame was the mirror's first frame ever, right after
  the switch from the bonnet camera to the head camera (`tools/frame_dips.py` lists them).
- Mechanism: r_encode includes `PipelineCache::process_pipeline_queue_system`. In Bevy 0.19.1
  (`render_resource/pipeline_cache.rs`, `create_pipeline_task`) macOS compiles every new pipeline
  with `block_on` on the render thread; Windows, Linux and Android compile on the async pool and
  skip the draw until it is ready (an object missing for some frames instead of a stall).
- Cause: the mirror camera (`cockpit.rs`) is created at scene build but stays `is_active = false`
  until the interior view shows a mirror. Its view key differs from the viewer's (Rgba8UnormSrgb
  image target, MSAA off, render layer 0), so none of its mesh pipelines were compiled under the
  warm-up cover; they compiled on the first cockpit frame (2.3 s on the Mac) and whenever a new
  material entered the mirror (the 450 ms frames).
- Fix: `pipeline_warmup::WarmWhileCovered`. A camera with the marker is kept active, looking from
  the viewer's eye, during the Plain and Dither phases (every mesh drawn and unculled, the fade and
  proxy variants), and handed back to its own system at Restore. The system that does it
  (`cover_cameras`) runs in PostUpdate before transform propagation: Bevy builds the directional
  light cascades and frusta for active cameras after propagation, and the render world unwraps a
  cascade entry for every extracted active camera (`bevy_pbr` light.rs), so switching a camera on
  later in PostUpdate (first attempt, inside the warm-up step) panicked on the first covered frame. The mirror carries it. Shared for
  every track, car and view; any future camera that is off until play needs it only adds the
  marker. The image after the cover is unchanged: the mirror's own system sets it active and places
  it on every frame it is shown, so a picture drawn under the cover is never displayed.
- Test: `pipeline_warmup::tests::warm_up_draws_unculled_then_dithered_then_restores_and_lifts_the_cover`
  (the marked camera is on under the cover from the viewer's eye, stays on against its system,
  off again at Restore).
- Result [V] on the PC: offscreen runs compile pipelines synchronously
  (`capture_pipeline_compilation synchronous=true`), like macOS, so they reproduce the stall. One
  Donington Lacetti drive per exe, 1500 ticks at 60 render fps, `--window-transitions
  600:C,660:C,720:C,780:C` (chase_close → chase_far → bumper → bonnet → head-cam),
  `GRID_PIPELINE_TRACE=1`, warm driver shader cache, no other cargo or grid process (private
  `local/ab/wt_ab.ps1`, runs `wt-a2`/`wt-b2`):

  | | before (F905) | after |
  |---|---|---|
  | pipelines at warm-up Done | 143 | 190 |
  | pipelines built after Done | 24 (20 on the head-cam frame, 3 later in head-cam, 1 screenshot) | 1 (screenshot) |
  | worst render frame after the head-cam switch | 1786.8 ms (encode 1768.2) | 55.0 ms (encode 31.9) |
  | warm-up cover time | 4.6 s | 5.7 s |
  | final head-cam frame (tick 1500, mirror in view) | — | 0 px differ, max delta 0 |

  The cover stays up about 1 s longer (warm driver cache). The fixed exe's first run, with the
  mirror's pipelines not yet in the driver cache, kept the cover up 17.0 s (old exe with all its
  pipelines cached: 3.5 s). Without the fix the
  same compilations happen mid-race on the first cockpit frame instead (2.3 s on the owner's Mac).
  Not yet confirmed on the Mac (docs/MACOS.md, "Capturing a log of frame dips").

### 2.6 Entities without a mesh asset under the cover: the crowd camera flash (Mac dips, F926)

- [V] Owner's Mac logs of 25 November 2026 (build 90af0c75, `GRID_PIPELINE_TRACE=1`, chase camera
  with view changes, cold and warm driver cache): both runs ended the warm-up with 188 pipelines
  and still built two after Done, both `alpha_blend_mesh_pipeline` used by
  `crowd/source-camera-flash`: id 188 (MSAA, main view) at the start and id 189 (no MSAA, the
  mirror) on the first head-cam frame. On macOS each compiles with `block_on` on the render thread.
- Cause: `crowd_billboards::install_flash` spawned its ten flash cards with an empty
  `Mesh3d(default())`; `update_flash` gives a card its first mesh (`flash_preview::event_mesh`) on
  the first flash. A handle without an asset is never queued, so the warm-up, which shows every mesh
  entity, had nothing to draw and the flash's alpha-blend variant was first specialised mid-race.
- Fix: each card now spawns with its own asset, `flash_preview::idle_mesh()`: the same vertex layout
  as every `event_mesh` (position, normal, UV, vertex colour, `u32` indices) with zero area and zero
  opacity. The warm-up shows it in every view like any mesh and builds the flash pipelines under the
  cover; after the cover `update_flash` hides idle cards as before, and `SoupMesh`-style in-place
  writes keep one asset per card. A card has no area, so nothing is drawn even where it is shown.
- Census: with `GRID_PIPELINE_TRACE=1`, `pipeline_warmup_meshless count=N empty_handle=E` counts,
  once at the Dither phase, the entities whose `Mesh3d` handle has no asset (E of them hold the
  default handle), and `pipeline_warmup_meshless_group` lines group them by visibility, standard
  material, parent and `Aabb` (release builds carry no component names). After Done,
  `pipeline_warmup_meshless_filled frame=F n=N` reports (checked once a second) how many of them
  have since received a mesh: each such entity can build pipelines mid-race, as the flash cards
  did; give its spawner a placeholder mesh of the real layout.
- Result on the PC (offscreen, synchronous compile like macOS; F926): the old exe already built the
  flash pipelines under the cover there (frames 8/20/32, the first flash came early), the new one at
  frames 2/15/28; Done at frame 43 with 190 pipelines in both, one pipeline after Done in both (the
  screenshot pass), images 0 px. Whether the miss happens depends on when the first flash falls
  relative to the cover, so the PC cannot show the Mac miss itself; the Mac run confirms it.

### 2.7 Interactive window retest of the race start (row 113, F1414)

- [V] Eight silent autopilot window runs (release build of 2026-12-12, 2560 × 1369, render height
  720, `window_frames = 0,30`, `GRID_PIPELINE_TRACE=1`): Washington with vsync ×2 and with
  `present_mode = auto_no_vsync` ×3, Spa with vsync and without, Milan without.
- Warm-up: Done at render frame 110 to 174 (646 to 704 pipelines, 6.4 to 11.1 s); then
  `drive_start_hold … reason=warmup_done` and `fade_to_clear` on the next frame. No pipeline was
  built after Done within the 30 s recorded on any track. Washington built none in the whole run;
  Spa and Milan built 7 and 6 later, mid-race (glass shards of broken windows and opponent cars'
  alpha-blend variants, one of which waited 13 frames: row 284).
- Whole frame (`tools/whole_frame_blink.py`; `blink_detect.py` skips frames where over a quarter of
  its tiles change, so it cannot see a whole-frame blink): 0 events in 3 runs (Washington vsync and
  no vsync, Spa vsync; 845 to 1037 frames). Around the cover lift the mean luminance rises
  monotonically from 0 to its level over the 1 s fade; the largest one-frame step is 5.7 to 9.1
  (of 255), the fade's own slope.
- Regions (`blink_detect.py`): 10 to 64 events per run, all but 0 to 4 per run in the chase-view
  band; the crops show the HUD speedometer digits, the FPS overlay, the player car's body and
  passing roadside boards, none at the start. Milan: 0.
- So the start blink of the owner's playtest (prototype 170678e6ce36, before the warm-up) is not
  reproduced on this PC after F726, with vsync or without. Not covered: the owner's own machine and
  view settings.
- The census still lists shadow-level ornament parts without a shadow pipeline after Done
  (`pipeline_missed_casters`: Washington 606 of 4537, Spa 877 of 7004, Milan 734 of 6787; examples
  `trees/facing/!g`, `trees/sheet/!v`), though none built a shadow pipeline later in these runs:
  row 283 (§2.8: a census artefact).

### 2.8 Specimens: parts that appear or change after the warm-up (rows 284, 283)

Some draws only exist later in the race: the glass shards of a window that breaks, and a car-glass
pane whose material changes (a window cracks and gets a new material). The warm-up never saw
those mesh and material pairs, so their pipelines compiled mid-race and the parts were missing for
1 to 13 frames (row 284, §2.7). The fix is shared by every car and track:

- `pipeline_warmup::WarmSpecimens` is a list of draws to show under the cover. Systems add a
  (mesh, material) pair or any bundle while the warm-up is open; Plain and Dither spawn each one as
  a tiny `warm-up specimen` entity (scale 0.001, `NoFrustumCulling`, with the dither range), so it
  takes every pass and view the real part takes. Restore removes them; the list closes at Done.
- Glass shards: `damage_parts` makes the one shard mesh and material at scene start and registers
  it (it was made on the first broken window before).
- Car-glass panes (`pane_slab`): each new (mesh, source material) pair registers twice, with the
  source StandardMaterial (it draws until the pane copy of a new material is prepared) and with the
  copy, keeping the part's render layers and `NotShadowCaster`.
- The car layer: the shadow pass of cascade 0 builds its own variant (signed caster depth,
  `FIRST_CASCADE_SIGNED_DEPTH_WITNESS`), and `shadow_layout::car_casters` kept only the player
  car's casters there, so the specimens never reached it. The filter now keeps specimens too.
- Specimens are left out of the car reflection overlay's part list.

After the row 393 change, a specimen needs `Fades` or an explicit
`VisibilityRange` to compile the dithered form. `pane_slab::warm_specimens`
registers both materials but does not copy `Fades` from the real pane.
The real part can therefore warm the dithered pane copy while the
dithered source material first appears during damage. The stock optics
specimen uses an explicit range; see [the Windows glass comparison](GRAPHICS_ARCHITECTURE.md#windows-and-android-measurement-notes-q63).

Row 283's census (`pipeline_missed_casters`) counted every ornament part absent from the shadow
cascade lists. Most of them never enter a list by design: `NotShadowCaster` parts, and parts that
cast through their shadow twin (`source_trees::swap_shadow_twins` puts the twin in the list in
place of the part). No tree shadow pipeline was built after Done in any run. The census now prints
`missed` (casters with no shadow draw), `not_caster` and `via_twin` separately.

[V] Silent autopilot window runs (release build of this change, render height 720,
`GRID_PIPELINE_TRACE=1`, `GRID_PIPELINE_FINGERPRINT=1`, 2200 ticks): Spa, Milan, Washington.

| track | late pipelines before (row 113 runs, F1414) | after shards only | after (this change) | pipelines at Done | missed casters |
|---|---|---|---|---|---|
| Spa | 7 | 5 | 0 | 683 | 0 (not caster 134, via twin 773) |
| Milan | 6 | 4 | 0 | 730 | 0 (not caster 298, via twin 436) |
| Washington | 0 | 0 | 0 | 688 | 0 (not caster 29, via twin 577) |

The intermediate build (specimens without the car-layer filter) still built one pipeline per run
mid-race: the player car's glass in the cascade 0 shadow pass, with signed caster depth. The
specimens add 13 to 20 pipelines, all under the cover. Spa reached Done only at render frame
about 720 (35 to 39 s) in all three builds, because it ran first after each rebuild: pipelines
compiled about one per frame there and about seven per frame on Milan and Washington run next,
which points to a cold driver shader cache (interpretation; the §2.7 runs reached Done in 6.4 to
11.1 s on every track; row 292).
The specimens are drawn under the black cover only, so the race picture does not change; no crop
comparison applies.

### 2.9 Why Enhanced builds about 700 pipelines (row 281)

[V] Milan and Washington window runs (§2.8, `GRID_PIPELINE_FINGERPRINT=1`): 729 and 686
pipelines at Done, 696 and 653 distinct descriptors, but only 341 and 322 distinct draws
(vertex/fragment shader, shader defs and material layout, without the view). The rest are the same
draws specialised for other views. By view key on Milan:

| view key (layout 0) | pipelines | drawn by |
|---|---|---|
| main view, MSAA 1, full prepass | 239 | the chase/cockpit camera |
| same layout, MSAA 2 | 146 | private two-sample replays that keep the stock label: `object_samples` (mesh samples), `encoded_lamp_owner` and its opaque backing, `crowd_pairs`; all built before Done |
| `mesh_view_layout::15` (no prepass) | 99 | the car reflection probe's six faces (layer 27, MSAA off) |
| prepass with motion vectors | 53 | the main view's prepass |
| `environment_map:15` | 46 | a camera with an environment map and no prepass (not pinned) |
| shadow prepass | 45 | shadow cascades |
| others | 101 | blit, tone mapping in shader, lamp and further private passes (17 with an unnamed `Type2` layout) |

The Users trace scans only Bevy's material pipeline caches, so it shows no users for the MSAA 2
set, which private passes draw. Every set belongs to a live view: no set is compiled and never
used. Removing one would drop a pass (dynamic reflections, the two-sample coverage of panes and
lamps) or change its look, so nothing is removed here. The remaining lead is sharing pipelines
between views whose layouts differ only in bindings the shader does not read, for example
the probe faces with the main view, which needs a Bevy view-key change (row 291).

### 2.10 Cold warm-up: compile threads and the disk cache save (row 393)

Bevy compiles each render pipeline as one task on its async compute pool, which gets a quarter
of the cores, at most 4. `mobile::init_threads` now builds that pool first with
`pipeline_threads(cores)`: half the cores, at least Bevy's count, at most 8 (8 on the 20-thread
PC, 4 on an 8-core phone). `GRID_PIPELINE_THREADS=N` sets it for measurements; the run logs
`pipeline_threads version=1 cores= async_compute=`.

[V] Cold A/B (`local/perf-sim/cold_ab.ps1`, Le Mans 24, 300 ticks, `frame_split_smoke`): every arm
runs a never-run copy of the release executable (the driver keeps its shader cache per
executable) with an empty data folder, one after another under the exclusive gpu and build
locks (no compiles beside them); one run per arm, RTX 4070, Vulkan:

| arm | Dither starts | Restore | Done | pipelines at Done | start hold (steps) |
|---|---|---|---|---|---|
| 4 threads (Bevy's default) | 20.9 s | 33.4 s | 36.2 s | 670 | 2021 |
| 8 threads (new default) | 17.3 s | 26.5 s | 28.5 s | 720 | 1481 |
| 8 threads, `GRID_PIPELINE_CACHE=0` | 17.0 s | 25.9 s | 27.8 s | 707 | – |
| 16 threads | 15.4 s | 23.4 s | 25.4 s | 707 | 1155 |

Every arm reached `drive_script_complete`. The two 8-thread arms differ by 0.7 s, so the 4 → 8
step (−21 %) is well above run-to-run spread; 16 threads gain another 3 s on one run each, which
was not repeated. The pipeline counts at Done differ because the phases end on frame and
quiet-time limits while compiles run in parallel.

[V] The disk cache save does not contend with the compiles: the first save took 97–102 ms in
the three cached arms, and switching the cache off changed Done by 0.7 s. The 19.3 s save of
F1446 `hz-main` (and its 66 s warm-up) did not reproduce on a quiet machine; that run had other
work beside it. [I] Its length came from that load, not from the save path.

[V] After the cover lifts there is no frame of 50 ms or more (`frame_hitch`) in the whole
12000-tick Le Mans 24 run or the 3000-tick Milan run (`local/perf-sim/smoke-lm24`,
`smoke-milan`, executable with a warm driver cache); their 137 and 89 hitch lines all fall
behind the cover (12.3 s and 7.4 s of the 13.7 s and 9.3 s warm-ups).

[V] Repeat (F1550, tag `044556`, same conditions, two runs per arm): Done at 37.2/38.8 s
with 4 threads, 28.6/27.5 s with 8 and 24.9/24.7 s with 16. No `frame_hitch` after Done except
one 65 ms frame in one 16-thread run. 8 threads stay the default: 16 gain 3.5 s cold and about
1 s with a cache, only on machines with more than 16 hardware threads, while every compile
thread holds its own driver compile memory on a PC that is memory-bound during builds.

[V] Where the time goes (diagnostic timers around the global shader and layout cache locks in
`start_create_render_pipeline`, a local patch to bevy_render, reverted; `instr-t8a`, cold,
8 threads, 726 pipelines): summed over the compile threads, 3.4 s waiting for the lock, 4.9 s
holding it (naga_oil composition and the shader module) and 163 s in
`device.create_render_pipeline`, about 0.21 s per plain pipeline and 0.38 s per dither variant.
[I] Cold, the driver's compile is the limit, not the lock.

[V] The disk cache after an update (the previous build's `pipeline-cache` file copied into the
data folder, `status=loaded`, two runs per arm): Done at 15.4/15.1 s with 8 threads and
14.6/14.1 s with 16. So 25–28 s is only the first start (no file yet); a player who updates
waits about 15 s on Le Mans 24. With the file, plain pipelines take about 7 ms in
`create_render_pipeline` and the lock becomes the serial limit (14 s of summed waiting at 8
threads, 34 s at 16), but the `VISIBILITY_RANGE_DITHER` variants still take 0.30–0.36 s each:
the Dither phase ran from 5.3 to 13.4 s of the 15.4 s.

[V] The disk cache never gains the dither variants. A run seeded with the file of an earlier
seeded run (`g2-t8g2-trace`) is as slow in Dither (5.5 → 13.4 s), and a seeded run saves the
file at the size it loaded (36191 KB → 36191 KB in four runs, at most +0.4 MB in the others)
although about 150 dither variants compiled again. A second run of the same executable copy
(`w1-t8w-trace`, the driver's own per-executable cache now warm) took 7.8 s instead of
15.6 s, Dither 4.8 → 7.0 s. [I] The driver's own cache keeps those pipelines and the
application `VkPipelineCache` passed through wgpu does not; why is open (row 449, in
bevy_render/wgpu). The lock limit of the cached plain phase is row 450.

[V] Row 449 diagnosis (F1564; probes as local patches to wgpu-hal and bevy_render, reverted;
runs `local/row449/runs/r1`–`r6`, Le Mans 24, 8 threads unless noted, gpu lock, RTX 4070, Vulkan):

| run | Done |
|---|---|
| cold (no file, never-run executable path) | 30.6 / 24.8 s |
| previous run's file, never-run path | 15.5 / 14.7 / 13.7 s |
| previous run's file, 1 compile thread | 41.1 s |
| driver's own cache warm (same path again) | 7.0 s |
| new build written over a warm path | 8.6 s |
| the same new build at a never-run path | 21.2 s |

- The key does not change between runs. Every stage's SPIR-V hashes the same as in the cold run,
  naga takes about 0.5 s summed, and 63 of the 64 pipelines that take over 200 ms with the file
  have the same SPIR-V and the same non-shader state (vertex buffers, primitive, depth, targets,
  layout) as a pipeline of the cold run.
- Which pipelines stay slow depends on when the cold run created them, not on their size. By the
  cold run's completion order in tenths, the share slow with the file is 0.00–0.04 for the first
  seven tenths and 0.17–0.32, 0.35–0.46 and 0.63–0.74 for the last three; large early pipelines
  (30–40 k words) take 0.1 ms, large late ones up to 1.3 s. A single compile thread keeps the
  same pattern (0.30 / 0.35 / 0.63), so concurrent creation is not the cause.
- The file does not miss them because of when it is saved: saving again every 10 s through a
  6000-tick run, cold and seeded, gives the same size (34137 → 34189 KB after two late
  pipelines, then flat), and a seeded run saves a file byte-identical to the one it loaded.
- Eight `VkPipelineCache` objects instead of one (keyed by label, shader defs and entry points)
  saved 49 MB in total against 34 MB, and a loaded shard grows when another track adds pipelines
  (Long Beach after Le Mans: 73 MB), but the seeded run was no faster (16.8 s) and the late
  tenths stayed slow (0.47 / 0.46 / 0.74). Not kept.
- [I] NVIDIA's driver (621.47) serves the early pipelines of an application `VkPipelineCache` and
  only part of the late ones, while its own internal cache, keyed by the executable's path, serves
  all of them: a build written over a path that has run before starts in 8.6 s. Nothing found in
  wgpu or bevy_render decides which pipelines the driver serves. The next probe is
  `VK_EXT_pipeline_creation_feedback`, which reports the per-pipeline cache hit (row 460).
- The in-game updater renames the new executable onto the running one's path
  (`grid-app/src/update.rs`), so an update through it keeps the driver's cache. A release
  downloaded by hand carries the version in its file name and starts at a new path (row 461).

[V] Dither variants only for meshes that can fade (`pipeline_warmup::Fades`, step 3 of this
section's list): of the 218 dither variants a Le Mans 24 start compiled, 128 remain.
Done, 8 threads, same conditions as above:

| case | before (two runs) | `Fades` only | pipelines at Done |
|---|---|---|---|
| cold, 8 threads | 28.6 / 27.5 s | 23.6 / 23.9 s | 726–739 → 643 |
| cold, 16 threads | 24.9 / 24.7 s | 22.3 s | 739 → 630 |
| previous build's cache, 8 threads | 15.4 / 15.1 s | 12.9 / 12.8 s | 726 → 643 |

Both traced runs (`fd-t8b-trace`, `fds-t8s-trace`) create no new pipeline after Done through
the three races and the wreck restart of `frame_split_smoke`, the same as before the change
(`tr-t8s-trace`), and log no `frame_hitch` after Done; every run reached
`drive_script_complete`.

[X] Rejected: giving each fading mesh its step-0 range for one Plain frame so its dither
variants compile beside the plain ones. It compiled 181 dither variants instead of 128 (during
Plain every ornament level is drawn as a caster, so the variants differ from those Dither
needs), the Dither phase still took 4.5 s, and Done got later: 26.4/25.6 s cold, 14.0/14.1 s
with a cache (`fl-*`, `fls-*`; patch `local/perf-sim/flash_dither_rejected_full.patch`).

[X] Rejected: a sharded shader cache (row 450, F1566). Each compile thread picks one of N
`ShaderCache`s, each with its own naga_oil composer, by the hash of its fragment (else vertex or
compute) shader and defines; `set_shader` and removals go to every shard, and the layout cache is
locked only around its lookup. Runs `local/row450/runs/r3` and `r4`, Le Mans 24, 8 compile threads,
gpu lock, RTX 4070, Vulkan; lock times summed over the compile threads:

| case | arm | Done | lock wait | lock hold |
|---|---|---|---|---|
| previous run's cache | before (two runs) | 20.5 / 23.4 s | 19.8 s | 5.1 s |
| previous run's cache | 1 shard (two runs) | 22.3 / 28.6 s | 15.9 s | 4.9 s |
| previous run's cache | 4 shards | 20.0 s | 5.5 s | 6.6 s |
| previous run's cache | 8 shards (two runs) | 21.6 / 25.5 s | 4.6 / 3.8 s | 8.8 s |
| cold, order alternated | before | 44.2 s | 5.6 s | 7.5 s |
| cold, order alternated | 1 shard | 37.7 s | 4.8 s | 6.6 s |
| cold, order alternated | 8 shards (two runs) | 36.1 / 31.5 s | 1.8 / 1.6 s | 9.6 / 9.2 s |

- The lock wait goes, Done does not move beyond the noise between equal runs (up to 6 s here,
  with other sessions compiling beside the gpu lock). The compile threads wait for the driver,
  not for each other (rows 460, 461). Each composer composes the imported modules again, so the
  summed hold grows with the shard count.
- An earlier 8-shard cold run reached Done in 7.2 s and saved an 18 MB cache file instead of
  34 MB. The order-alternated rerun did not repeat it: that run met the driver's own per-path
  cache (row 461), not a shard effect.
- Composing or creating shader modules outside the lock instead was rejected first: module
  creation took 0.24 s of a 5.0 s hold.
- [V] wgpu 29 without its `std` feature (Bevy enables it with default features off) keys error
  scopes by a stub thread id, so all threads share one scope stack. Shader modules created on
  several threads at once then pop each other's scopes: "Mismatched pop_error_scope call", then a
  poisoned shader cache lock. A shader cache lock covers one app only. Hosted screens share
  their device, and a new screen can open a disk pipeline cache while the previous app still
  creates shaders. The same panic occurred on `front-end-build` during a return to the menu.
  `grid-app` now enables wgpu's `std` feature for real thread IDs, including Bevy's calls on
  that device. `tests/shared_device.rs` opens overlapping scopes on two threads and closes
  them in opening order. This does not require sharding or a change to the shader cache lock.
- One of the 13 runs of that build lost its Vulkan device during the warm-up (row 463).

Open: about 24 s of cover on a first start and 13 s after an update on this PC, bounded by the
driver's compile time (rows 460 and 461; row 450's lock is not the limit); the phone's 2 → 4 threads are not measured
(row 444).

## 3. Evidence

Rows 284, 283 and 281: `local/r284/` (runs `a-*` shards only, `b-*` without the car-layer
filter, `c-*` this change; `run.ps1`, `batch.sh`) and the audit scripts in `local/r281/`.

Private, `local/blink/`: traces `t60.log` (before), `t60-fix*.log` (after), captures `w-*`,
`x-*`, and the detector `blinks.py`. Results are in F726.


## Diagnostic final capture readiness (G365)

The final offscreen Screenshot request now waits until Warmup is absent or Done.
The prior180-frame capture threshold alone could coincide with the black cover
or temporary all-level visibility. Update observes Done on the frame following
PostUpdate restoration/cover removal. This does not disable or retune warm-up.
Temporal/motion readback protocols still require their own ready-frame admission;
waiting only for the final PNG does not validate earlier sampled buffers.
