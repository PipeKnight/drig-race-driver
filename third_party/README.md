# Vendored upstream crates

Patched copies of upstream crates, used through `[patch.crates-io]` in the workspace
`Cargo.toml`. They are not workspace members (`exclude = ["third_party"]`), so the workspace
Clippy and tests do not run on them; the tests that cover each patch live in DRIG's own crates.
Each folder keeps its upstream licence files. Every changed line is marked with a
`// DRIG patch (F-number)` comment (`# DRIG patch` in `Cargo.toml`), so a Bevy upgrade can
re-apply or drop the patch: `grep -rn "DRIG patch" third_party`.

Files here keep the upstream bytes, LF line endings included: `.gitattributes` marks
`third_party/** -text`, and prepush's sanity step fails on a text file here that contains CR.
A CRLF `.wgsl` copy changes how Bevy's shader preprocessor reads `#ifdef` lines, and so the image
(F877). A checkout made before that attribute may still hold CRLF files; re-check it out with
`Remove-Item -Recurse third_party; git checkout -- third_party`. Copy new vendored crates from the
registry source (`~/.cargo/registry/src/`), not through `git apply`, which writes CRLF under
`core.autocrlf=true`.

## bevy_render 0.19.1

- [G495](../docs/GRAPHICS_ARCHITECTURE.md#prepare-mirror-work-items-directly-on-apple-silicon-g495).
  `src/view/mod.rs` extracts the opt-in `CpuUnpackBins` camera marker.
  `src/batching/gpu_preprocessing.rs` reads the instance slot exposed in
  `src/render_phase/mod.rs` to populate the work item list directly. DRIG
  marks only the cockpit mirror on Apple silicon. Use `GRID_CPU_UNPACK_BINS=0`
  in developer builds to compare. Run `bin_buffer_upload.rs` with and
  without `GRID_WBIB_ALWAYS_UPLOAD=1` to check the original GPU fallback.

- G492. In `src/batching/gpu_preprocessing.rs`, Apple silicon Macs reuse a
  read-only zero offset for exact single-bin tables. Check the full mapping
  after removals. Keep private tables for holes and multiple offsets.
  `bin_buffer_upload.rs` exercises growth, removal and slot reuse.

- F1805: cheaper draws and smaller uploads per frame.
  - `src/mesh/allocator.rs` keeps where each allocated mesh lies (`located`), so a draw needs one
    lookup instead of up to five (`mesh_slices`, `mesh_morph_target_slab`; callers in bevy_pbr
    `src/render/mesh.rs`). `src/slab_allocator.rs` gains `slab_slice`.
  - `src/render_resource/sparse_buffer_vec.rs`: `set` leaves out a value that is already there; a page is
    copied in one piece; up to half of a buffer goes through the scatter pass (upstream 15 %); the pass
    is submitted with the frame's other command buffers, first in line, instead of on its own; until its
    pipeline is compiled, buffers are uploaded whole (upstream loses those changes). The pages of the
    instance input and culling buffers hold 16 elements instead of 256, except on Apple silicon Macs.
  - Tests: the allocator's `the_kept_place_of_a_mesh_equals_the_slab_allocators`,
    `crates/grid-app/tests/sparse_scatter.rs`.

- G491. On Apple silicon Macs, `src/render_resource/sparse_buffer_vec.rs`
  uploads dirty pages directly in at most eight writes. See
  `metal_upload_ranges.rs` for the range planner. All targets retain a
  dirty bit for a partial final page after growth or truncation. Exercise
  both paths with `crates/grid-app/tests/metal_upload_ranges.rs`.

- F1605: `bevy_core_pipeline/src/upscaling/node.rs` and
  `bevy_render/src/view/window/screenshot.rs` encode the output attachment
  pass even when the final blit pipeline is pending. Obtaining the attachment
  already requests presentation. Without a pass, Vulkan can present an
  undefined image and reuse a signalled acquire semaphore. Check cold window
  starts and the first screenshot after each screen change with the Khronos
  validation layer (see `docs/ROBUSTNESS_RESEARCH.md`, Race Day Vulkan losses).

- F1795: `bevy_render/src/render_resource/pipeline_cache.rs`
  (`block_on_render_pipeline`) compiles the awaited pipeline at once on the
  calling thread, also when its shader arrived after a first failed try.
  Upstream waits for a background task that can sit behind hundreds of others,
  and returns with the error of a shader that is not loaded yet.
  `bevy_core_pipeline/src/upscaling/mod.rs` asks for the window's blit pipeline
  again every frame until it is ready (not after a broken shader), and
  `upscaling/node.rs` clears the window to black instead of the clear colour
  while it is missing. Check with
  `crates/grid-app/tests/awaited_pipeline.rs` and a cold start without a driver
  cache (`docs/PIPELINE_WARMUP.md`, "The cover itself").

- Upstream: crates.io `bevy_render` 0.19.1, crate sha256
  `fc86a32b2eef9859e1e7d323c6d1a9150fe77aa17c30fd05abebc12f645929dc` (the `Cargo.lock`
  checksum), git commit `b56fc29d3016e641754765244b5ba3f9cc504671` of bevyengine/bevy, path
  `crates/bevy_render` (`.cargo_vcs_info.json`). Licence: MIT or Apache-2.0 (`LICENSE-MIT`,
  `LICENSE-APACHE`).
- Copied unchanged from the registry source, then patched (F875):
  - `src/render_phase/mod.rs`: `RenderMultidrawableBatchSetGpuBuffers` gets a `needs_upload`
    flag, true for a new batch set and set again by the only four places that change its two
    CPU-side buffers: `insert`, `remove` (an entity enters or leaves a bin),
    `allocate_indirect_parameters` (a new bin) and `remove_bin_if_empty` (a bin goes).
  - `src/batching/gpu_preprocessing.rs`: `write_binned_instance_buffers` uploads a batch set's
    `render_binned_mesh_instance_buffer` and `bin_index_to_indirect_parameters_offset_buffer`
    only while the flag is set or a buffer has no GPU allocation yet, then clears the flag.
    The GPU buffers keep their contents between frames and the shaders only read them
    (`unpack_bins.wgsl`).
- Why: Bevy retains bins across frames, but uploaded both buffers of every multidrawable batch
  set in every view and phase each frame. Each upload costs about 1.7 µs whatever its size, and
  96-98 % of them were unchanged (F875 probe: derby 1.30 ms, Donington 0.69 ms of uploads per
  frame). Measured gain: F875, docs/PERFORMANCE.md.
- `GRID_WBIB_ALWAYS_UPLOAD=1` restores the upstream upload of every batch set each frame, kept
  as a fallback and for A/B timing and image checks (docs/PERFORMANCE.md, F875).
- Test: `crates/grid-app/tests/bin_buffer_upload.rs` renders lit, shadowed meshes and then
  despawns, spawns with new meshes, moves entities to other batch sets, hides and shows them,
  and switches shadow maps off and on (shadow views go and come back); two steps only insert
  (a spawn into an existing bin, showing a hidden entity). Each change lands on one frame; the
  two frames after it and a later one must equal a fresh app's render of the same scene. It
  fails when the flag is dropped from `insert` (F875). It needs a GPU and runs in prepush's
  full tier.
- Upgrading Bevy: drop the patch if upstream uploads only changed bin buffers itself;
  otherwise copy the new release here and re-apply the marked changes, checking that no new
  code path changes the two buffers without setting the flag. After any change here, the
  coordinator refreshes the shared build seed (`tools/build_seed.ps1`).
- Patched again (row 158): `src/lib.rs` keeps the render device's `RenderAdapterInfo` in a
  `OnceLock` (`drig_note_render_adapter`, `drig_render_adapter`), filled by
  `RenderResources::unpack_into` in `src/settings.rs`, so that decisions whose callers pass only
  the device limits (bevy_pbr `skins_use_uniform_buffers`) can apply Bevy's Adreno model check.
- Patched again (row 494): `src/batching/gpu_preprocessing.rs` has `DrigGpuPreprocessingCap`, an
  optional render-world resource that lowers the mode `GpuPreprocessingSupport::from_world`
  chooses. Only the diagnostic `device_profile` (docs/SETTINGS.md) inserts it, so a desktop GPU
  can run the path of a phone without GPU preprocessing; without the resource nothing changes.
- Patched again (F935): `GRID_BEVY_PARALLEL_FINISH=1` defers every render
  system's `CommandEncoder::finish` to the submit and runs them in parallel on the compute pool.
  - `src/renderer/render_context.rs`: `PendingCommandBuffers` keeps finished buffers and
    deferred encoders in one list in push order (`PendingItem`, `push_unfinished`). `take`
    finishes them, in parallel through `ComputeTaskPool::scope` when there are two or more, and
    returns the buffers in that order, followed by the `push_encoder` encoders as upstream.
    `RenderContextState`'s `SystemBuffer::queue` pushes its encoder unfinished while the switch
    is on. `parallel_finish_enabled` reads the variable once (without it, the value given to
    `set_parallel_finish_default`, off unless the app sets it; DRIG's mobile preset turns it on
    since F965, after phone pair 6: render thread 25.8 -> 21.6 ms) and both are re-exported from
    `src/renderer/mod.rs`.
  - Why: wgpu 29 records the backend commands only in `finish` (wgpu-core
    `CommandEncoder::encode_commands`, under the encoder's own lock and a shared read of the
    device's snatch lock). Upstream finishes each system's encoder in turn on the render thread
    when it applies the system's commands. On the phone (F935) the 3D camera's finishes alone
    took 4.2 ms of the 9.8 ms encode, between the 3D camera's last marker and the 2D camera's
    first (frame_split `enc`).
  - Test: `crates/grid-app/tests/parallel_finish.rs` pushes 24 copy encoders, deferred,
    finished and trailing, and checks on the GPU that each one ran right after the one pushed
    before it. It needs a GPU and runs in prepush's full tier.
  - Upgrading Bevy: drop it if upstream finishes encoders in parallel itself; otherwise re-apply
    it and check that every pending encoder still goes through `take`.
- Patched again (F1111 step 5, owner decision OWNER_QUEUE Q31): a persistent pipeline cache.
  - `src/render_resource/drig_pipeline_cache.rs` (new): when the app has named a folder
    (`drig_set_pipeline_cache_dir`) and the device has `Features::PIPELINE_CACHE` (wgpu 29:
    Vulkan only), `DiskCache::open` creates one `wgpu::PipelineCache` from
    `<folder>/<wgpu::util::pipeline_cache_key>.bin` and prints a `pipeline_cache status=` line.
    The file is DRIG's header (magic `DRIGPC01`, payload length, FNV-1a hash, adapter
    fingerprint) and wgpu's `get_data` payload; a bad magic, length, hash or fingerprint discards
    it, wgpu's own header check falls back to an empty cache with `fallback: true`, and a
    validation error on creation (inside an error scope) also starts empty. After 2 s without a
    newly finished pipeline, the data is written on a background thread to a temporary file that
    is renamed over the old one. `drig_pipeline_cache_status` and `drig_pipeline_cache_saves`
    are for the test. Re-exported from `src/render_resource/mod.rs`.
  - `src/render_resource/pipeline_cache.rs`: `PipelineCache` holds the `DiskCache`, passes its
    cache to both pipeline creation sites (upstream `cache: None`), counts finished pipelines and
    calls `DiskCache::frame` at the end of `process_queue`.
  - DRIG sets the folder to `<data dir>/pipeline-cache` (`texture_upload.rs`
    `render_creation`); `GRID_PIPELINE_CACHE=0` (dev builds) is the upstream path with no cache,
    and another value names the folder. Metal, DX12 and GLES print `status=unsupported` and run as
    upstream; macOS keeps its own shader cache.
  - Why: a new executable or a cleared driver cache compiles every pipeline again at the first
    loading screen (docs/PIPELINE_WARMUP.md 2.4).
  - Test: `crates/grid-app/tests/pipeline_cache_file.rs` starts four headless apps in one
    process: no file (`missing`, then one written), `loaded`, then a garbage file (`bad_magic`)
    and a flipped payload byte (`bad_hash`), each rejected, rendered past and rewritten. It needs
    a GPU and runs in prepush (`--include-ignored`).
  - Upgrading Bevy: drop it if upstream passes a persistent pipeline cache itself; otherwise
    re-apply the module and the five `pipeline_cache.rs` changes listed above (`drig_disk`,
    `drig_finished`, `drig_cache`).
- Patched again (CAR_REFLECTIONS 4.7): one command encoder per camera schedule (`ViewEncoder`).
  - `src/renderer/render_context.rs`: the `ViewEncoder` resource (initialised in `src/lib.rs`,
    re-exported from `src/renderer/mod.rs` with `view_encoder_enabled` and
    `set_view_encoder_default`). Between `begin` and `end`, `RenderContext` borrows the view's open
    encoder on first use (`ensure_device`) and hands it back when the system parameter drops;
    `add_command_buffer` closes the borrowed encoder in front of the added buffer, in the view's
    item list, so the command order stays upstream's. `end` queues the items in order.
    `view_encoder_enabled` reads
    `GRID_BEVY_VIEW_ENCODER` once (`1` on, any other value off; without it the value given to
    `set_view_encoder_default`, off unless the app sets it; DRIG turns it on on every platform).
  - `bevy_core_pipeline/src/schedule.rs`: while the switch is on, `Core3d` and `Core2d` run with
    the single-threaded executor (their systems then run in apply order, as on the phone since
    F983), and `camera_driver` wraps each run of those two schedules in `begin` and `end`.
  - Why: upstream gives every render system its own encoder, so each view costs about fourteen
    encoders, finishes and submitted command buffers, each with wgpu's fixed per-buffer work
    (an internal transit buffer and tracker merge per submitted buffer). With `original` car
    reflections a frame has 17 views and about 256 command buffers (21 with the static map).
  - `RenderContext::split_view_encoder` closes the current section for deferred finish.
    `split_view_encoder_with_overlap(true)` starts its `finish` on the compute pool when it has
    multiple workers. `PendingItem::Finishing` holds the task in its original slot, and `take`
    awaits it in the same scope as deferred encoders. No worker blocks on another worker and
    no early queue submission is needed. See [the CPU timings](../docs/GRAPHICS_AA_COST.md#overlapping-command-encoding-with-camera-recording).
  - Test: `crates/grid-app/tests/view_encoder.rs` runs nine chained `RenderContext` systems that
    mix an overlapped section, a deferred section and added buffers, once shared and once upstream.
    It checks on the GPU that every step observed the previous write: 10 buffers with splits
    (8 without parallel finish), versus 13 upstream. It needs a GPU and runs in grid-app prepush.
  - Upgrading Bevy: drop it if upstream shares encoders between a view's render systems itself;
    otherwise re-apply it and check that no render system inside a camera schedule pushes to
    `PendingCommandBuffers` directly (such a buffer would jump ahead of the view's commands).

### Drawing part of a binned phase

`bevy_render/src/render_phase/mod.rs` adds `BinnedRenderPhase::render_where`. It draws only the
meshes whose batch set key passes a filter, with the batches the phase already prepared.
`render` calls it with a filter that keeps everything. The crowd pass (`crowd_pairs.rs`) uses it
to draw the spectators alone. Reapply it when upgrading Bevy.

### Scalar storage in a bindless slab (G496)

`bevy_render/src/render_resource/bindless.rs` adds `SharedBuffer`. Like `Buffer`, the material
supplies its layout entry. Its count is always scalar. Reapply with the corresponding
`bevy_pbr` allocator change below until upstream supports one shared buffer per slab.

### Indirect parameters by render phase (G497)

In `bevy_render/src/batching/gpu_preprocessing.rs`, group the eight independent buffer
writes of one phase on Apple silicon Macs. Keep the existing scope and its completion
barrier. Recheck all eight writes on upgrade and compare against
`GRID_METAL_GROUP_INDIRECT=0` with the GPU test in `crates/grid-app/tests/bin_buffer_upload.rs`.

### Instance input uploads (G498)

On Apple silicon Macs, `bevy_render/src/batching/gpu_preprocessing.rs` uses 32-element
dirty pages for current instance inputs. It handles output allocation checks inline
when both late parameter buffers are empty and skips empty work item uploads unless
the occlusion path is active. On upgrade, recheck the empty-write behavior of
`RawBufferVec` and `PartialBufferVec`, including late buffer growth.

`bevy_render/src/render_resource/metal_upload_ranges.rs` bridges the smallest
remaining gap at the eight-write cap. The direct path owns the complete CPU data
and still needs a full upload after allocation. Run the range tests and the ignored
Metal readback in `crates/grid-app/tests/metal_upload_ranges.rs` after changes.

### Names of render pass spans (row 791)

In `bevy_render/src/diagnostic/mod.rs`, `PassSpanGuard::end` frees the span's name before it forgets the
guard. Upstream (0.19.1, and its main branch on 27 December 2026) leaks every name that is not a constant.
Test: `crates/grid-app/tests/pass_name.rs`.

## wgpu-core 29.0.4

- Upstream: crates.io `wgpu-core` 29.0.4, crate sha256
  `2f519832254e56965a9940c4af57dcb75f702b6f6fa4a0b172f685395843a4d7` (the `Cargo.lock`
  checksum), git commit `e99f5305ded96ff7006f0714d043a7f735bd45c2` of gfx-rs/wgpu, path `wgpu-core`
  (`.cargo_vcs_info.json`). Licence: MIT or Apache-2.0 (`LICENSE.MIT`, `LICENSE.APACHE`).
- Copied unchanged from the registry source, then patched (F886):
  - `src/command/pass.rs`: `PassState` gets `bind_dedupe: Option<BindDedupe>`, two sets of bind
    group addresses (`Arc::as_ptr`). `set_bind_group` merges a bind group's buffer and texture usage
    states into the pass's usage scope only the first time the pass sets that group, and
    `flush_bindings_helper` registers its buffer and texture memory init actions only the first time
    the pass flushes it. The raw `set_bind_group` still runs on every flush, and the bind group
    is still added to the command buffer's tracker on every set.
  - `src/command/render.rs`: render passes start with `BindDedupe::for_render_pass()`.
  - `src/command/compute.rs`: compute passes start with `None` (unchanged path; they merge per
    dispatch).
- Why: when a render pass alternates two bind groups, upstream redoes both steps on every switch,
  one tracker merge and one init-action check per resource. A bindless material slab holds 60-100+
  textures, and DRIG's transparent phase alternates each car pane with its reflection overlay
  (about 140 switches per frame in Donington), so the encode on the render thread paid this many
  thousand times per frame. Re-merging the same states changes nothing (the union is idempotent, and
  a conflict would already have failed the first merge), and re-registering the same init actions
  only appends duplicates, which are filtered again at submit; the discard list cannot gain entries
  inside a pass. The pass's tracker holds each bound group's `Arc` until the command buffer is done,
  so an address is not reused within the pass. Measured gain: F886, docs/PERFORMANCE.md.
- `GRID_WGPU_BIND_DEDUPE=0` restores the upstream path, kept as a fallback and for A/B timing and
  image checks.
- Test: `crates/grid-app/tests/bind_dedupe.rs` renders overlapping alpha-blended quads whose
  transparent sort alternates two material types (pipeline and bind group switch on every draw),
  textured with images the GPU first sees in that frame, once with the dedupe and once with
  `GRID_WGPU_BIND_DEDUPE=0` (two child processes), and requires identical frames. It needs a GPU and
  runs in prepush's full tier.
- Lazy Transit command buffer (F943, off by default, `GRID_WGPU_LAZY_TRANSIT=1`):
  - `src/command/mod.rs`: `InnerCommandEncoder::ensure_transit_open` opens the submit-time
    "(wgpu internal) Transit" hal command buffer unless it is open; `insert_barriers_from_device_tracker`
    takes the inner encoder and opens it only when it has a barrier to record; `lazy_transit()` reads
    the switch once.
  - `src/command/memory_init.rs`: the buffer and texture init steps call `ensure_transit_open` before
    each command they record; their error type `InitMemoryError` adds the device error of that open.
  - `src/device/queue.rs`: `queue_submit` opens the Transit buffer up front only with the switch off,
    and closes and pushes it in front of the submitted buffer only when it is open.
  - Why: upstream begins, ends and submits one extra hal command buffer for every submitted command
    buffer, also when it records nothing. Bevy submits about 27 command buffers per frame, and
    `queue_submit` took 2.95 ms per frame on the phone's render thread (F928). In steady state most
    of them need no barrier from the device tracker and no memory init. With the switch off the
    order of calls is upstream's (open, barriers, close), so off is the unchanged path.
  - Test: `crates/grid-app/tests/lazy_transit.rs` submits six command buffers, twice, with the switch
    on: a never-written buffer and a never-drawn texture must read as zeros (memory init), a copy
    chain across two command buffers and a render-pass clear read by the next command buffer must
    arrive (barriers). It needs a GPU and runs in prepush's full tier.
- Usage scopes clear only their members (row 448, on by default, `GRID_WGPU_FULL_SCOPE_CLEAR=1`
  restores upstream):
  - `src/track/metadata.rs`: `ResourceMetadata::clear` sets only the `owned` slots of `resources` to
    `None` and keeps the vector's length; `full_scope_clear()` reads the switch once.
  - `src/track/buffer.rs`: `BufferUsageScope::clear` keeps its `state` vector; a non-member's state
    is never read, because inserting the buffer overwrites it.
  - Why: a pooled usage scope is cleared after every render and compute pass and then sized again to
    the device's highest resource index. Upstream drops and refills the whole vectors, so every pass
    costs time in proportion to all buffers and textures the device ever made: about 39 % of
    `CommandEncoder::finish` on Milan. With the patch, render-thread submit drops 12.4 → 9.4 ms there
    (37 → 42 FPS at 1080p); `insert` and `remove` keep `owned` and `resources` in step, so the
    cleared scope is the same as upstream's.
- Compute passes reuse their intermediate trackers (row 452, on by default,
  `GRID_WGPU_COMPUTE_TRACKER_POOL=0` restores upstream; `GRID_WGPU_FULL_SCOPE_CLEAR=1` also turns it
  off):
  - `src/track/mod.rs`: `ComputePassTrackerPool`, `Tracker::new_compute_pass` and
    `Tracker::recycle_compute_pass`; `src/device/resource.rs`: the device's `compute_pass_trackers`
    pool; `src/lock/rank.rs`: its lock rank; `src/command/compute.rs`: takes the tracker from the
    pool and returns it after the pass's barriers are recorded.
  - `src/track/buffer.rs`, `src/track/texture.rs`: `clear_for_reuse` drops the members' resources,
    the pending transitions and the complex texture states, and keeps the state vectors, which are
    overwritten when a non-member is inserted. `src/track/metadata.rs`: `compute_tracker_pool()`
    reads the switch once.
  - Why: upstream builds a fresh intermediate tracker for every compute pass and sizes its buffer
    vectors to the device's highest buffer index, so each pass allocates, zeroes and frees memory in
    proportion to every buffer the device ever made (about a fifth of `CommandEncoder::finish` on
    Milan after row 448).
- Command census (row 469, diagnostic, off unless `GRID_WGPU_CMD_STATS=1`):
  - `src/drig_cmd_stats.rs`: per pass label (digits folded to `#`) it counts passes, direct draws,
    indirect calls and their maximum draw counts, pipeline, bind-group and buffer binds, dispatches,
    and copies. Every `GRID_WGPU_CMD_STATS_FRAMES` presents (default 600) it prints one
    `wgpu_cmd_stats` line of per-frame totals and the 40 busiest `wgpu_cmd_stats_pass` lines to
    stderr, then resets. `src/command/render.rs`, `src/command/compute.rs`: count commands in the
    encode loop; `src/command/transfer.rs`: copies; `src/present.rs`: the report hook.
  - Why: row 469 needs to know which objects still get individual draws each frame. With the
    switch off the cost is one cached atomic load per pass.
- Free command encoders are destroyed at an idle wait (row 566):
  - `src/command/allocator.rs`: `CommandAllocator::drop_free_encoders`; `src/device/resource.rs`:
    `Device::maintain` calls it after a `PollType::Wait` without a submission index that left the
    queue empty. grid-app waits like that between races (`front_end_host::reclaim_devices`).
  - Why: upstream keeps every encoder it ever made and resets its Vulkan pool without releasing the
    memory. Each load needs many large encoders at once, and the front end keeps one device for all
    races, so the driver's share of the heap grew from race to race. The next frame makes the few
    encoders it needs again.
- Render-thread pools (F1964, each on by default with its own switch):
  - Pass command vectors (`GRID_WGPU_PASS_VEC_POOL=0` turns it off): `src/command/mod.rs`
    `PassCommandPool` on the device (`src/device/resource.rs` `pass_commands`, lock rank
    `DEVICE_PASS_COMMANDS`). `RenderPass::new` and `ComputePass::new` take an emptied command and
    dynamic-offset vector from it; `encode_render_pass` and `encode_compute_pass` give theirs back
    after the encode loop. At most 256 pairs per pass kind; a vector past 65536 commands is freed.
  - Command encoder trackers (`GRID_WGPU_ENCODER_TRACKER_POOL=0`, also off with the row 452 pool):
    `src/track/mod.rs` `Tracker::new_encoder` and `recycle_encoder`. Command encoders
    (`src/command/mod.rs`) and the queue's pending writes (`src/device/queue.rs`) take their buffer
    and texture trackers from the row 452 pool; `EncoderInFlight::release` (called from
    `LifetimeTracker::triage_submissions` in `src/device/life.rs` instead of a plain drop) returns
    them once the GPU has finished the submission. Ported from gfx-rs/wgpu pull request #10862
    "Reuse command buffer and pass trackers" by VitaminCpp (open, head 680451ed, MIT or Apache-2.0),
    adapted to the existing row 452 pool instead of upstream's new `TrackerPool`.
  - Surface texture usage scope of `Queue::submit` (`GRID_WGPU_SUBMIT_SCOPE_REUSE=0`):
    `src/device/resource.rs` `CommandIndices::surface_scope`. `submit` takes it under the
    command-index write lock it already holds, clears it between command buffers instead of
    building a new one, and empties it (dropping its textures) before putting it back.
  - Why: a perf profile of the render thread on Milan at 1080p (F1951) spent about a
    fifth of `render_system` in heap traffic, mostly vectors that every pass and every submit grew
    from empty again and freed: pass commands for `set_bind_group`, `set_pipeline`, draws and
    dispatches, and `TextureUsageScope::set_size` sized to the device's highest texture index.
    No wgpu release up to 31.0.1 changes either path.
- DRIG patch (G537), Apple silicon Macs with Metal. In `src/metal_staging.rs`,
  `src/device/resource.rs`, `src/device/queue.rs` and `src/resource.rs`, retain retired
  staging buffers per device for `Queue::write_buffer`. Round the backing allocation to a
  size class and copy exactly the requested range. Never lend pooled memory to public
  mappings or texture uploads. The existing queue submission lifetime determines
  when a buffer is safe to reuse. The idle pool is under 20 MiB per device. Use
  `GRID_METAL_STAGING_POOL=0` before device creation to disable it. On upgrade, check
  the submission retirement path and Metal shared storage semantics, then run
  `grid-app`'s `metal_upload_ranges` tests including ignored GPU readbacks.
- Upgrading wgpu: drop the patch if upstream stops re-merging and re-registering a bind group already
  used in the pass; otherwise copy the new release here and re-apply the marked changes
  (`grep -rn "DRIG patch" third_party/wgpu-core`). After any change here, the coordinator refreshes
  the shared build seed (`tools/build_seed.ps1`).

## bevy_pbr 0.19.1

- G491. In `src/render/mesh.rs` the GPU culling fast path on Apple silicon
  Macs leaves bit-identical model-space bounds clean. It still updates
  transforms and motion history. See the matching bevy_render change.

- Upstream: crates.io `bevy_pbr` 0.19.1, crate sha256
  `244ae7d618b51a59c913c36b0564a295cd85ea91a5e777b542bb7bdb846a23d6` (the `Cargo.lock`
  checksum), git commit `b56fc29d3016e641754765244b5ba3f9cc504671` of bevyengine/bevy, path
  `crates/bevy_pbr` (`.cargo_vcs_info.json`). Licence: MIT or Apache-2.0 (`LICENSE-MIT`,
  `LICENSE-APACHE`).
- Copied unchanged from the registry source, then patched (designed in F874, landed in F893):
  - `src/pbr_material.rs`: `StandardMaterialKey::DISPLAY_SIGNAL` (bit 0x800000), set by a negative
    `emissive_exposure_weight`, pushes the shader def `DRIG_DISPLAY_SIGNAL`. The app's car lamps use it
    (`lamp_signals/display.rs`), so no other material compiles their code (row 743).
  - `src/render/drig_bind_group_cache.rs` (new): `BindGroupCache`, keyed on the layout and, per
    entry, the binding index and a clone of the bound buffer (with offset and size), sampler or
    texture view. A clone keeps its resource alive, so a reallocated buffer, another range or a new
    view always gives a new key, and a bind group is never handed out for other resources. Entries
    not used in the last 64 frames are dropped (F1805; it was two): Bevy swaps two
    preprocessing buffer sets, so a bind group returns every other frame, and those of views that are
    not drawn in every frame return later still. A hit clones and allocates nothing. Binding arrays, acceleration structures and external
    textures bypass the cache. `CachingRenderDevice` wraps `RenderDevice` for the callers.
  - `src/render/gpu_preprocess.rs`: `prepare_preprocess_bind_groups` creates its bind groups
    (bin unpacking, frustum culling, indirect parameters, reset of indirect batch sets) through
    the cache.
  - `src/light_probe/generate.rs`: `prepare_generated_environment_map_bind_groups` reuses a light
    probe's bind groups while its input key (texture, view, sampler and layout ids, sizes) is
    unchanged; Bevy never reuses these ids.
    DRIG can also stage a static sky update across consecutive frames on macOS.
    The private diffuse map and the frozen mip chain share the binding lifetime.
    [G482](../docs/GRAPHICS_ARCHITECTURE.md#mac-sky-refresh-and-opponent-placement)
    splits the six diffuse faces between two dispatches in `environment_filter.wgsl`.
    [G494](../docs/GRAPHICS_ARCHITECTURE.md#spread-sky-filtering-across-four-frames-on-apple-silicon-g494)
    adds a four-frame path on Apple silicon. Filter two faces at a time into the private map,
    then compute specular lighting and publish the complete diffuse map. The two-frame fallback
    still finishes the last two faces at publication. Run the ignored `environment_map_switch`
    test on Metal to check that both paths keep partial updates private and match a whole update.
    On Apple silicon, [G539](../log/G0539.md) also uses the frozen 16×16 mip of the 512×512
    atmosphere cube for diffuse integration. An 8×8 tile shares reads across its output
    pixels. The sky's image handle must resolve to the actual input texture. Authored
    cubes keep the original filter. Set `GRID_METAL_INTEGRATE_SKY=0` in a developer
    build to compare. The Metal test checks directional response, uniform light and
    staged publication using a known six-face input.
    [Controls and measurements](../docs/GRAPHICS_ARCHITECTURE.md#desktop-sky-cache-and-split-lighting-updates).
  - `src/render/mod.rs`: declares the module. `Cargo.toml`: `wgpu` dependency (the key holds wgpu
    handles).
  - `src/atmosphere/node.rs` (G543) reuses the transmittance and multiscattering
    tables on Apple silicon Macs when both F905 bind groups, both compute pipelines,
    the atmosphere and the integration settings match the previous invocation.
    The view-dependent tables still update every frame. See [G543](../log/G0543.md)
    for the Metal readback checks and timing results.
  - `src/atmosphere/resources.rs` and `src/atmosphere/environment.rs` (F905):
    `prepare_atmosphere_bind_groups` and `prepare_atmosphere_probe_bind_groups` create their bind
    groups (LUTs, sky, environment cubemap) through the cache instead of six new ones per frame.
  - `src/ssao/mod.rs` (F905): `prepare_ssao_bind_groups` creates its four bind groups through
    the cache and keeps the five depth mip views of an unchanged preprocessed-depth texture
    (texture id compare; new views every frame would never hit the cache). Views of textures no
    camera uses any more are dropped in the same frame. `prepare_ssao_textures` keeps the
    read-only `thickness_buffer` while `constant_object_thickness` is unchanged; upstream wrote a
    new one every frame, so the SSAO bind group over it never hit the cache.
  - `src/atmosphere/mod.rs` (F905): re-exports `AtmosphereBindGroups` and
    `AtmosphereProbeBindGroups`, made `pub` (were `pub(crate)`) so the test below can read them.
  - `src/render/skin.rs` (row 158): `skins_use_uniform_buffers` also returns true on every
    Qualcomm Adreno GPU (`bevy_render::get_adreno_model` of the adapter recorded in bevy_render),
    so every skinned mesh (cockpit driver, tyre-wall slabs) takes Bevy's uniform-buffer skin path
    there. On the Adreno 740 (Vulkan driver of 06/04/23) the storage path drew no skinned mesh at
    all, without a validation error; the uniform path draws them at the same GPU cost (phone A/B,
    F-entry of row 158). Other Adreno models are assumed to share the fault, like Bevy's own
    Adreno quirks; desktop GPUs keep the storage path. `GRID_BEVY_SKIN_UNIFORM=1` or `=0`
    overrides the choice. The decision is made once and logged (`skin_path uniform=...`); all
    callers choose their path through this function. `drig_skin_uniform_choice` holds the rule;
    test `skin_path_is_uniform_on_adreno_unless_switched` in `crates/grid-app/src/mobile.rs`.
  - `src/material.rs` (row 456, F1567): `check_entities_needing_specialization`
    walks its change query on the system's own thread instead of upstream's `par_iter`. The filter
    is a few tick and handle checks per entity and usually matches nothing, so the task scope cost
    more than the walk, once per material type (29 types) a frame, and its wait ran unrelated
    compute-pool tasks inside the system. The same entities come out (only their order in
    `changed` may differ, which nothing reads). Summed thread time 1.3-1.8 ms to 0.04-0.20 ms a
    frame, PostUpdate 0.17-0.29 ms shorter (docs/PERFORMANCE.md). `GRID_SPEC_CHECK_PAR=1`
    restores the parallel walk for A/B timing and image checks.
  - `src/material.rs` (row 758, F1874): `check_entities_needing_specialization`
    looks up the mesh of every entity (`AssetChanged<Mesh3d>`) only in frames with an added mesh.
    For modified meshes `mark_3d_meshes_as_changed_if_their_assets_changed`, which runs before it,
    has already marked the `Mesh3d` components. It also marks the meshes of changed materials, from
    the entities it found, instead of a second walk per material type in
    `mark_meshes_as_changed_if_their_materials_changed`. Test
    `material_checks_find_what_bevys_filter_finds` in `crates/grid-app/src/main_systems.rs`.
    `GRID_SPEC_CHECK=0` restores both. Since 27 December 2026 it compares the change ticks of
    whole table columns (`drig_changed_rows`) and asks for changed material assets only in frames
    with such an event; the same test compares it with Bevy's filter.
  - `src/material.rs` (row 462, F1735): `get_mesh_instance_world_from_local`
    reads the input uniform with a bounds check and `get_unchecked` instead of upstream's `get`,
    which scans the whole free-index list on every call. The index comes from the entity's live
    `RenderMeshInstanceGpu`, so it is never on that list; the list keeps every slot freed since
    start (loading, debris), and each transparent item paid the scan in the queue and in
    grid-app's re-centring. Upstream main of 22 December 2026 still scans. `r_sort` fell from
    0.58 to 0.09 ms a frame over a Milan race (server A/B in the log entry).
    `GRID_WFL_FREE_CHECK=1` restores the scan for A/B timing.
  - `src/medium.rs` and `src/atmosphere/functions.wgsl` (row 506): the scattering medium's two
    lookup tables use `Rgba16Float` on a GPU without `FLOAT32_FILTERABLE` (Adreno 740; upstream's
    `Rgba32Float` tables with a filtering sampler fail validation there and the game quits). The
    stored values are multiplied by `MEDIUM_LUT_SCALE` (65536, in both files) and divided again
    in the shader, so half floats keep their precision at coefficients near 1e-6 per metre. GPUs
    with the feature keep 32-bit tables. `GRID_BEVY_ATMOSPHERE_HALF=1` forces the half floats for
    picture checks on a desktop. Tests: `medium::tests`.
- Why: Bevy recreated about 160-260 of these bind groups per frame (F873). Each creation and drop
  goes through wgpu's device and hub locks, the Vulkan descriptor-allocator mutex and the
  pending-writes path, which other render systems take at the same time (F886 profile: create_bind_group
  24.8 % of the wgpu samples, much of it spinning on those locks). The cache reuses 72-77 % of them
  (F874). Measured gain: F893, docs/PERFORMANCE.md.
- `GRID_BEVY_BIND_GROUP_CACHE=0` restores the upstream path, kept as a fallback and for A/B timing
  and image checks.
- Tests: `crates/grid-app/tests/bind_group_cache.rs` (a cached bind group only for an identical
  layout and resources; a reallocated buffer, another range, a new view or a new layout gives a
  new one; a bind group returning every other frame still hits),
  `crates/grid-app/tests/environment_map_switch.rs` (switching a camera's environment map, as
  between tracks, changes the generator bind groups each time and keeps them between switches) and
  `crates/grid-app/tests/atmosphere_ssao_bind_groups.rs` (an Enhanced-like camera keeps its
  atmosphere, probe and SSAO bind groups over unchanged frames; a resized target gives new SSAO
  texture bind groups, F905).
  They need a GPU and run in prepush's full tier.
- Upgrading Bevy: drop the patch if upstream keeps these bind groups itself; otherwise copy the new
  release here and re-apply the marked changes (`grep -rn "DRIG patch" third_party/bevy_pbr`).
  After any change here, the coordinator refreshes the shared build seed (`tools/build_seed.ps1`).

### Directional lighting in the cockpit mirror

The macOS mirror removes its cascade frusta before light visibility.
The DRIG patch in `bevy_pbr/src/render/light.rs` checks for the view's
frusta before enabling directional shadow maps. Keep the sun and the
main camera's cascades. When upgrading, check for both the per-view
flag and the later shadow pass that reads the frusta.
[Camera checks](../docs/GRAPHICS_ARCHITECTURE.md#mirror-cascades-and-opponent-reflection-warm-up-on-macos)

### Authored night light of a view

The DRIG patch in `bevy_pbr/src/render/light.rs` and `mesh_view_types.wgsl` appends
`AuthoredNightLight` (four vectors) to the per-view light uniform. It is zero unless the
application inserts the resource. `night_lights.rs` reads it for trees and ground cover.
[Night scenery](../docs/NIGHT_LIGHTS.md)

### Bindless fallback of extended materials

Upstream `ExtendedMaterial` builds its layout and bind group in bindless form whenever both halves
have a bindless slot count, even when `bindless_supported` of one half is false on the device. The
allocator and the shader then use the per-material form and the layout no longer matches. The DRIG
patch in `bevy_pbr/src/extended_material.rs` also falls back when `bindless_supported` is false, so
mapped ornaments fall back on devices without the required texture arrays or indexing support.
On upgrade, drop the patch if upstream checks `bindless_supported` in `unprepared_bind_group`
and `bind_group_layout_entries`.

### Shared storage binding in material slabs (G496)

`bevy_pbr/src/material_bind_groups.rs` reuses buffer identity and reference counting for the
`SharedBuffer` type above. Reject a distinct buffer at the same index while the slot is live.
Bind slot zero as one buffer even when other arrays require padding. On upgrade run the
`grid-app` test `shared_buffer` with `--ignored` on a GPU and check both mapped paths in a race.

### Freed slots of extended materials

`bevy_pbr/src/material_bind_groups.rs`, `get_bindless_index_table`: upstream 0.19.1 compares the
wrong way round in its binary search. An extended material has two index tables, so freeing one
never found the table of its base and left the base's data slot and its texture and sampler
references behind on every change. The fix is upstream's own, by ssbr
(<https://github.com/bevyengine/bevy/pull/25848>, MIT or Apache-2.0, merged after 0.19.1); only
the comment is ours. `crates/grid-app/tests/shared_buffer.rs` covers it (GPU, prepush's full
tier). On upgrade drop the patch once the release contains that pull request.

### Pre-upscale lighting and cockpit visibility

In `bevy_pbr`, `render/clustered_forward.wgsl` selects light tiles using
the final main-pass viewport. DLSS chooses its input size after light
preparation. `render/grid_cockpit_ownership.wgsl` reads the part of the
ownership mask rasterized at that size. `deferred/pbr_deferred_functions.wgsl`
and `ssr/{ssr,raymarch}.wgsl` use the main-pass helpers in
`render/view_transformations.wgsl` to reconstruct camera rays and address
the rendered region of depth and colour textures. On upgrade, check the
[scaled and native window cases](../docs/GRAPHICS_DLSS_QUALITY.md#pre-upscale-lighting-and-coverage-checks)
before dropping any of these changes.

### Scenes without local lights (issue 102)

Two changes for weak tile GPUs (Mali-G68 in issue 102), with a reference switch in grid-app:

- `bevy_pbr/src/render/pbr_functions.wgsl` wraps the clustered point and spot loops of
  `apply_pbr_lighting` in `#ifndef NO_CLUSTERED_LIGHTS`. The comment lines `// Point lights
  (direct)`, `// Spot lights (direct)` and `// directional lights (direct)` stay outside the
  guards, because grid-app's night lights and source projector patch the file at those anchors
  and pin its SHA-256 (`night_lights.rs`, `source_projector.rs`).
- `bevy_pbr/src/render/mesh.rs`: the view key bit `NO_CLUSTERED_LIGHTS` (1 << 51, a free bit
  between the DRIG bits and `BaseMeshPipelineKey`; a const assertion checks the overlap) and the
  render-world resource `ClusteredLightsUnused`. grid-app (`light_clusters.rs`) decides it only
  while the loading cover or the pipeline warm-up runs, so a light that appears during a race never
  causes new pipelines; such a light logs `clustered_lights event=missed` and stays unlit until the
  next cover. `GRID_CLUSTERED_LIGHTS=keep` keeps the loops.

On upgrade, re-apply the guards with the anchors unchanged, update both pinned hashes, and check that
bit 51 is still free in `MeshPipelineKey`.

### The sky inside the opaque pass (issue 102)

- `bevy_core_pipeline/src/core_3d/main_opaque_pass_3d_node.rs`: the optional resource
  `MainOpaquePassTail` draws after the skybox inside the opaque pass. grid-app's sky (`sky/main_pass.rs`)
  can use it instead of its own load/store pass before the transmissive pass, but only with
  `GRID_SKY_OWN_PASS=0` for now: the opaque-pass path washed out the clouds (backlog row
  806). Without the resource the node is unchanged.

### The road's single sun-shadow fetch (issue 102)

- `bevy_pbr/src/render/pbr_functions.wgsl`, behind the shader def `GRID_SUN_SHADOW_GIVEN`: two private
  variables (`grid_sun_shadow_light`, `grid_sun_shadow`) and, in `apply_pbr_lighting`'s directional loop,
  `shadow = select(1.0, grid_sun_shadow, i == grid_sun_shadow_light)` instead of
  `fetch_directional_shadow`. grid-app's road shader (`track_surface.wgsl`) fetches the sun's shadow once
  and sets them, so the loop has no fetch site of its own (Mali: registers and spills). Only the road
  pipeline sets the def; every other material is unchanged.
- Valid for scenes with a single shadow-mapped directional light; grid-app logs
  `track_surface event=second_shadowed_light` if a second one appears. `GRID_ROAD_SHADOW_EACH=1` turns it off.
- The anchors that `night_lights.rs`, `source_projector.rs` and `lamp_signals/display.rs` patch are unchanged;
  the pinned SHA-256 in the first two follows the file.

### A material's own colour of the sun (row 696)

- `bevy_pbr/src/render/pbr_functions.wgsl`: the directional loop of `apply_pbr_lighting` multiplies each
  light's part by the material's `attenuation_color`, a stock field that is white by default and that Bevy
  reads only for transmission.
- `src/pbr_material.rs`: `StandardMaterialKey::SUN_TINT` (bit 0x1000000), set by a colour other than white,
  pushes the shader def `DRIG_SUN_TINT`, without which the multiplication is not compiled. In every lit
  shader it would cost registers: in a Mali model the road's program became 27 % longer.
- grid-app sets the colour for the metal and the inner parts of the cars' bodies where the reflection layer
  is not drawn (`car_baked_shading::SunTint`); every other material keeps its program and its picture. The
  SHA-256 of `pbr_functions.wgsl` is pinned in `night_lights.rs` and `source_projector.rs`.

## bevy_light 0.19.1

- F1988. `src/cluster/assign.rs`, `assign_objects_to_clusters`, while lamps are clustered
  on the CPU (every night race here):
  - `KeptSpheres` keeps the clusters' bounding spheres of each view until the grid, the depth range or the
    projection changes; upstream computes them anew in every frame. So that the depth range holds still, its
    far end goes up in steps of a quarter of a power of two (`stepped_far_z`).
  - A spot light's cone is tested against the clusters of a row eight at a time (`KeptSpheres::hits`),
    with upstream's formula. With the same grid the lists are the same.
  - The row that holds a lamp's centre is that of the centre projected to each depth. Upstream takes the
    lamp's own row for every depth and so leaves a lamp out of a cluster it reaches in rare cases.
  - `KEPT_CLUSTER_SPHERES` and `EXACT_CLUSTER_ROWS` bring back upstream's ways, for the comparison in
    `crates/grid-app/tests/vendored_scenes.rs`.

## bevy_camera 0.19.1

- F1988. `src/visibility/mod.rs`: `visibility_propagate_system` finds the objects whose
  `Visibility` or parent changed by comparing whole columns of change ticks,
  `mark_newly_hidden_entities_invisible` and `reset_view_visibility` go through whole columns too. Upstream
  asks each object on its own. Test: `crates/grid-app/tests/vendored_scenes.rs`.

## wgpu-hal 29.0.4 and bevy_core_pipeline 0.19.1 (Vulkan pre-rotation, F927)

- Upstream: crates.io `wgpu-hal` 29.0.4, crate sha256
  `97ace1c17727311c22a46e4e3faf56ea6de81af99dcc839bdfb54857b94d448d`, git commit
  `e99f5305ded96ff7006f0714d043a7f735bd45c2` of gfx-rs/wgpu, path `wgpu-hal`; and crates.io
  `bevy_core_pipeline` 0.19.1, crate sha256
  `2564f1ba766532e8eeb20059133ff6703e8dd5c3864b92378d0d1c541096ef12`, git commit
  `b56fc29d3016e641754765244b5ba3f9cc504671` of bevyengine/bevy, path `crates/bevy_core_pipeline`
  (the `Cargo.lock` checksums and `.cargo_vcs_info.json`). Licence: MIT or Apache-2.0.
- Copied unchanged from the registry source, then patched (F927), all behind one switch that is off
  by default (`[diagnostics] pre_rotation = on` or `GRID_PRE_ROTATION=1`, docs/SETTINGS.md):
  - `wgpu-hal/src/lib.rs`: `drig_pre_rotation::{ENABLED, DEGREES, degrees()}`; grid-app sets
    `ENABLED` before the renderer exists.
  - `wgpu-hal/src/vulkan/swapchain/native.rs`: while `ENABLED`, the surface capabilities record the
    display's `currentTransform` (90, 180 or 270 degrees clockwise when supported, else 0) and the
    swapchain is created with that `preTransform` instead of `IDENTITY`.
  - `bevy_render/src/view/window/mod.rs`: the surface is configured with width and height swapped
    for 90 and 270 (the panel's own orientation); the resize path queries the capabilities before
    it sizes the surface. `drig_pre_rotation_degrees()` gives the rotation to the upscaling pass.
  - `bevy_core_pipeline/src/upscaling/`: a camera that draws to a window uses a blit pipeline with
    `DRIG_PRE_ROTATE_90/180/270` (`blit/blit.wgsl` samples the source at the rotated position), and
    a camera viewport's scissor rotates with it. The camera's own views, sizes and UI stay in the
    window's orientation; only the last pass, the one that writes the swapchain, rotates.
- Why: wgpu always asks for an `IDENTITY` pre-transform, so on a phone held in landscape the
  compositor rotates every frame (Android's Vulkan pre-rotation guide: extra composition or GPU
  work per frame). docs/ANDROID_GPU.md section 4 and F927 hold the phone A/B.
- With the switch off (default, every desktop and every saved setting) the code paths equal
  upstream: `degrees()` is 0, the pre-transform stays `IDENTITY` and the usual blit pipeline is
  used. Desktop Vulkan reports an `IDENTITY` current transform, so even with the switch on nothing
  rotates there; the rotated path runs only on a rotated display (the phone).
- Upgrading: drop the patch if wgpu chooses the current transform itself (and Bevy rotates its
  last pass); otherwise copy the new releases here and re-apply the marked changes
  (`grep -rn "DRIG patch (F927)" third_party`). After any change here, the coordinator refreshes the
  shared build seed (`tools/build_seed.ps1`).

### wgpu-hal Metal presentation

- G514. In Immediate mode, scaled SMAA can wait for the preceding GPU completion
  after committing the next present. The wait is per surface and bounded. See
  [Donington traces](../docs/GRAPHICS_ARCHITECTURE.md#immediate-presentation-on-apple-silicon-g514).
  The FIFO clock below keeps its own history.

- G497. Detect one then three 120 Hz refreshes in contiguous presentation callbacks.
  Allow the next pair to finish one refresh earlier. Keep the usual bounds when
  feedback is stale or incomplete. See [measurements and limitations](../docs/GRAPHICS_ARCHITECTURE.md#metal-worker-waits-and-display-cadence-g497).
- G492. In `src/metal/cadence.rs`, keep the normal two-period deadline after
  a single 120 Hz catch-up interval. See the [paired drives](../docs/GRAPHICS_ARCHITECTURE.md#cockpit-allocations-and-metal-catch-up-intervals-g492)
  and the clock tests included by `crates/grid-app/tests/metal_passes.rs`.

### wgpu-hal: Vulkan acquisition timeouts

- `wgpu-hal/src/vulkan/swapchain/native.rs`: a timeout waiting for the previous
  submission must stop acquisition **before** reusing the semaphore. A timeout
  waiting for the image fence **after** successful acquisition keeps the image
  index, suboptimal bit and semaphore slot until that same fence signals. Return
  `SurfaceError::Timeout` in both cases. Treating `VK_TIMEOUT` as an unexpected
  device error instead invokes the device-lost callback. Real driver errors
  still use the usual mapping. Recheck both waits when updating wgpu.

### wgpu-hal: the Vulkan driver's fault report (backlog row 341)

- `wgpu-hal/src/vulkan/adapter.rs`: `VK_EXT_device_fault` is switched on where the driver offers it
  (not on Android). `device.rs`: `Device::fault_reader()`. `mod.rs`: `FaultReader::read()` calls
  `vkGetDeviceFaultInfoEXT` and returns its description, addresses and vendor codes as lines.
- grid-app reads it in the device-lost callback (`gpu_dred.rs`, `gpu_loss.rs`).
- Test: `a_vulkan_device_can_report_its_fault` (grid-app); a real loss is not provoked.

### wgpu-hal: read-only depth is not stored (backlog row 463)

- `wgpu-hal/src/vulkan/device.rs`, `make_render_pass`: a depth attachment in the read-only layout gets
  `VK_ATTACHMENT_STORE_OP_NONE` instead of `STORE`. `STORE` counts as a write even there, so a pass
  that also samples its depth raced with it (Vulkan synchronisation validation: `SYNC-HAZARD-WRITE-AFTER-READ`,
  first in the reduced tyre smoke). `adapter.rs`, `mod.rs`: `PrivateCapabilities::store_op_none`, true from
  Vulkan 1.3 on, never on Android (not checked there).
- Checked on an RTX 4000 SFF Ada (driver 620.73.04) with a small program: depth written, then read-only
  and sampled, then sampled again. Stock: 3 hazards a frame; patched: none; the depth values are kept in both.

### wgpu-hal: a removed DX12 device is lost (backlog row 198)

- `wgpu-hal/src/dx12/device.rs`, `get_fence_value` and `wait`: a completed fence value of
  `u64::MAX` returns `DeviceError::Lost`. D3D12 reports `UINT64_MAX` as every fence's completed
  value once the device is removed. Upstream treats that value as reached, so every wait succeeds
  and wgpu-core never calls the device-lost callback. Only `Present` (and the present-queue idle
  wait, which already checks `!0`) then notices the loss. wgpu's fence values are submission
  indices and never reach `u64::MAX`.
- Found by the test `gpu_loss::tests::a_removed_dx12_device_reports_the_driver_reason`: after
  `ID3D12Device5::RemoveDevice`, 236 submits and waits passed without a loss. Marked
  `DRIG patch (row 198)`; drop it when upstream checks the value itself.

## naga 29.0.4 (SPIR-V `SampleMask` as an array, F1181)

- Upstream: crates.io `naga` 29.0.4, crate sha256
  `b2bf919621e7975acb27d881bae2fb993e0d45c8e0446e85e6272971e00dc8df` (the `Cargo.lock`
  checksum), git commit `e99f5305ded96ff7006f0714d043a7f735bd45c2` of gfx-rs/wgpu, path `naga`
  (`.cargo_vcs_info.json`). Licence: MIT or Apache-2.0 (`LICENSE.MIT`, `LICENSE.APACHE`).
  `CHANGELOG.md`, `.cargo/`, `.gitignore` and `.gitattributes` of the crate are left out.
- Copied unchanged from the registry source, then patched:
  - `src/back/spv/mod.rs`: `Writer::sample_mask_vars` maps each `SampleMask` input or output
    variable to the pointer type of its `u32` element.
  - `src/back/spv/writer.rs`: `write_varying` declares a `BuiltIn SampleMask` variable as
    `u32[1]` instead of the IR's scalar `u32`; `load_io_with_f16_polyfill` and
    `store_io_with_f16_polyfill`, the only entry-point loads and stores of varyings, reach it
    through `OpAccessChain` to element 0 (`sample_mask_element`). The map is reset with the writer.
- Why: Vulkan requires the `SampleMask` built-in to be an array of 32-bit integers
  (VUID-SampleMask-SampleMask-04359; upstream issue gfx-rs/wgpu#7311, still open on trunk). AMD's
  LLPC compiler crashed (access violation in `lgc-frag-color-export`) on DRIG's crowd card fragment
  shader, which writes `@builtin(sample_mask)` (`crowd_preview.wgsl`, `GRID_SOURCE_CARD_COVERAGE`),
  as the first race frame compiled its pipelines: GitHub issue 103 on a Radeon RX 9070.
  docs/GRAPHICS_WINDOWS_GPU_TRIAGE.md has the offline reproduction with AMD's own compiler.
- Test: `crates/grid-app/tests/naga_sample_mask.rs` writes a fragment shader with the crowd cards'
  output shape and a `sample_mask` input, and checks that both variables are one-element `u32`
  arrays used only through element 0. No GPU needed.
- Upgrading wgpu: drop the patch once upstream naga declares `SampleMask` as an array (check
  `write_varying` in `naga/src/back/spv/writer.rs`); otherwise copy the new release here and
  re-apply the marked changes.

## dlss_wgpu 4.0.0

- Upstream crates.io crate checksum `75a51601d25ae0c9cc759d421fe40d3c5a031dd8c2e92970e9038a040ef178b4`.
  The upstream source revision is `323ba14a80b26718093ca4bebe9f6c1b6fef5e57`. The open-source crate retains
  its MIT and Apache-2.0 licences. The NVIDIA SDK and runtime are separate local inputs.
- `src/super_resolution.rs` retains NGX's optimal viewport and returns it from `render_resolution()`.
  The 4.0.0 implementation returned the minimum of the dynamic-resolution range. Native DLL and SDK
  compatibility stay at 310.5.3. Drop the backport after a dependency upgrade that includes the upstream fix.
  [Upstream changelog](https://github.com/bevyengine/dlss_wgpu/blob/main/CHANGELOG.md)
