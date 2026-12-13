# DLSS, ray tracing and path tracing roadmap

Implementation stages for temporal upscaling, hybrid ray-traced reflections and a path-traced reference renderer.

## Scope and implementation order

The accepted ordinary renderer is the comparison baseline. Use the same race, assets, cameras, simulation and replay for every mode. Shared policies use mesh and material data, capability and resource readiness. Track and car names identify validation cases.

| Workstream | First usable result | Dependency |
| --- | --- | --- |
| DLSS Super Resolution | Quality mode through Race Day with native-size HUD and a working raster fallback | Explicit internal and output sizes, existing native DLAA integration |
| Hybrid ray tracing | Optional one-bounce reflections for the shared vehicle paint material, including off-screen contributors | GPU-verified ray queries, shared scene acceleration structures and receiver data |
| Path tracing | Repeatable, accumulating paused-scene reference images in the existing capture workflow | Shared ray scene, hit materials and linear lighting |

Start with the paired resolution audit and DLSS Quality. Run the small ray-query capability probe independently of DLSS rollout. Feed the hybrid reflection work and path tracer from the same material and acceleration data. The path-traced reference has an independent completion gate. Real-time path tracing is a later release decision.

The repository baseline reviewed for the plan is `0b8eed64`. The lockfile pins Bevy 0.19.1, wgpu/Naga 29.0.4 and dlss_wgpu 4.0.0. The optional native `dlaa` build already uses Bevy's DLSS integration with SDK 310.5.3 and has qualified Windows/Vulkan/RTX captures at equal input and output sizes. `report_prepared` in `native_dlaa.rs` explicitly requires that equality. Runtime selection, prepared resources and actual GPU dispatch are separate observations. [Native DLAA](NATIVE_DLAA.md) · [DLAA delivery](../log/G0444.md) · [Ordinary graphics acceptance](ORDINARY_GRAPHICS_PARITY.md)

## Shared preparation

1. Record each main view's identity and history generation, frame and tick, input extent, destination viewport and output extent. Include camera view/projection and previous transforms, jitter units, depth convention and exposure domain at the producing and consuming passes. Put this in existing capture receipts and render diagnostics. Change only consumers proven to use the wrong extent or frame.
2. Inventory scene and output resources in the existing render schedule. Audit HDR color, MSAA resolve, depth/motion prepasses, sky, smoke, glass, thin-detail coverage, fog, `track_grade.rs` and UI. Trace source Type2 and Flashback effect boundaries against the existing native pass. Compute screen-space offsets and texture sampling from the actual allocation or viewport at that stage.
3. Enable optional features from the detected backend, adapter, feature bits and limits, driver/runtime support and successful pipeline/resource preparation. Record the requested and effective modes, plus reasons for fallback. Handle missing pipelines and scene data without using stale history. Keep startup/device failure distinct from an individual effect that can be bypassed. Test real device-loss behavior separately.
4. Reuse existing material and geometry extraction for the raster and ray paths. Keep linear light and encoded source data explicit. For the ray hit material, recover an actual shader response from authored inputs where that response is understood. Measure approximations before extending them across more material families.
5. Record an ordinary same-build baseline first. Lock route, weather and time, grid and seed, asset/LOD policy, output dimensions, physical state and replay camera. Use fixed-clock captures for visual matching and real frames for performance. Pin build, GPU, backend, driver and SDK provenance.

**Preparation gate.** With optional effects disabled, matched outputs and simulation telemetry agree with the baseline. Existing DLAA native-size motion and fallback continue to pass. Unsupported or ordinary packages still open a race through the regular menu. Proposed settings and runtime flags in this plan describe future interfaces.

## DLSS Super Resolution

### SR1. Fixed Quality mode on Windows Vulkan

- Extend the existing Bevy DLSS route with an explicit mode choice. Keep the existing DLAA identity and SMAA fallback. Use the SDK's reported optimal input dimensions for Quality with the exact desired output viewport. First qualify fixed resolution, including resize between frames. Verify how Bevy requests and applies SDK settings on the pinned version before adding wrappers. [NVIDIA DLSS SDK](https://github.com/NVIDIA/DLSS) · [NVIDIA Super Resolution programming guide](https://github.com/NVIDIA-RTX/Streamline/blob/main/docs/ProgrammingGuideDLSS.md)
- Allocate HDR scene color, depth and motion for their verified SDK input sizes and formats. Run one reconstruction at the main scene boundary, with linear HDR before display conversion and HUD. Render HUD, menus and text at the output size. Keep probe, reflection cubemap, mirror and shadow views on their own resolution policies. Preserve authored postprocessing where its ordering and resolution are verified. Test Type2 and Flashback with matching frames and effect transitions.
- Verify jitter phase and units, motion-vector sign and scale, reversed depth, clip/viewport conventions and exposure. Use known camera translations and moving/skinned/deforming objects to measure actual motion against reprojected points at both sizes. Audit wheel rotation, vehicle and glass damage, sky rotation and background disocclusions. Compare temporal history through camera cuts, resize/fullscreen, replay seeks, Flashback, restart, going back to the menu and loading a second race.
- Re-derive mip bias and filtering for the SDK ratio and effective material samplers. Audit track marks, decals, foliage, fence coverage, car liveries and the REMUS overlap. Preserve G444's thin-detail and smoke ordering. At reduced input size, explicitly test which depth, coverage and motion buffers each pass can read and at what size that pass composites. Qualify 1:1 DLAA alongside Quality using the same build. [DLAA delivery](../log/G0444.md)
- Resolve unsupported Quality to SMAA at output resolution before camera setup. Verify recoverable loss of the SDK context, resized or replaced surfaces, failed preparation and first valid presentation. Use the existing native package workflow and verify runtime notices and permitted distribution for the exact release.

**SR1 gate.** Show actual unequal-size SDK dispatches and final captures from the ordinary menu through an entire drive/replay sequence. Compare native DLAA, Quality and SMAA at the same output extents, with readable HUD and no conspicuous persistent new ghosts, flicker or incorrect smoke ordering. The unsupported case presents the raster fallback at native output size and records why. Report frame-time changes, including cases where render resolution is not the bottleneck.

### SR2. Additional modes and release support

Qualify Balanced, Performance and Ultra Performance with Quality, DLAA and SMAA
controls at the same output size. The [Super Resolution test matrix](GRAPHICS_DLSS_QUALITY.md#additional-super-resolution-presets)
covers 1080p, 1440p and 4K. Test odd viewport sizes, resizing and repeated scene loads.
Dynamic resolution needs a separate size-range, allocation and history test.
Ray Reconstruction is considered with the ray passes.

### Reflex and Frame Generation feasibility

Reflex can run independently. For a future Frame Generation integration use
Streamline Reflex and PC Latency Stats from the start. The existing Bevy Vulkan
initialization offers instance and device callbacks. The engine still needs a
shared frame token, Reflex sleep at the frame pacing boundary and matching input,
simulation, submission and presentation markers. Bevy's main and render schedules
must keep these markers associated with the frame that actually reaches present.
Measure latency and frame pacing with Reflex off, on and on plus Boost under
matched load. [NVIDIA Reflex guide](https://github.com/NVIDIA-RTX/Streamline/blob/main/docs/ProgrammingGuideReflex.md)

Frame Generation is a separate integration at swapchain and present. The NVIDIA
Vulkan sample verifies that single frame generation has a Vulkan integration
route. In this engine, prove Streamline access to the Vulkan entry points used by
wgpu, then provide HUD-free display colour, HUD information, depth and motion
vectors with the correct subrect and resource lifetime through present. Verify
device and runtime support, transitions through resize, menus and replay, and
frame pacing. Report real render FPS, presented FPS and latency separately.
Vulkan currently lacks Streamline's DLSS-G VSync feature and Dynamic Multi Frame
Generation according to the NVIDIA guide. [NVIDIA Frame Generation guide](https://github.com/NVIDIA-RTX/Streamline/blob/main/docs/ProgrammingGuideDLSS_G.md)
· [NVIDIA Vulkan sample](https://github.com/nvpro-samples/vk_streamline)

## Neural Rendering feasibility

Neural Rendering adds a separately controlled appearance pass. NVIDIA lists RTX 50 for official support. Community projects report experimental RTX 40 support with a different Neural Rendering runtime. The reported compatibility depends on driver and DLL versions. No local RTX 4070 Neural Rendering dispatch has been verified. [NVIDIA support table](https://www.nvidia.com/en-us/geforce/technologies/dlss/) · [Community runtime matrix](https://github.com/An0sTheGreat/DLAssAss-5-Tool/blob/main/README.md#supported-gpus)

Custom Shaders Patch for Assetto Corsa includes the pass in Extra FX. Its changelog documents HDR output, using the pass on its own and moving it ahead of the upscaler for comparison. The public release notes describe these control points. The built-in pass's native call and resource formats were not verified. [CSP 0.3.0 changelog](https://acstuff.club/patch//?info=0.3.0)

The community ReShade route mirrors the game's DLSS evaluation into a Direct3D 12 session. The source preserves each frame's scene color, depth, motion, subrect, jitter, exposure and history reset, then transfers the output back before the next consumer. This demonstrates cross-API resource ownership and ordering. The published Vulkan hardware checks use RTX 50 and other games. Our Bevy path already has a first reconstruction boundary in `Core3dSystems::EarlyPostProcess`, before Type2 and the HUD. A local experiment should compare a single Neural Rendering pass before and after the upscaler while preserving these inputs. Check day/night exposure, headlights, livery lettering, glass and smoke, camera cuts and resize. Measure the pass and any interop separately. [Vulkan bridge frame state](https://github.com/AlanBacker/dlss5-vk-bridge/blob/main/src/bridge.h) · [Vulkan transfer](https://github.com/AlanBacker/dlss5-vk-bridge/blob/main/src/vk_interop.inc)

## Hybrid ray tracing

### RT1. Capability and shared ray scene

- Start with a synthetic one-triangle hit/miss readback using the locked wgpu version, `EXPERIMENTAL_RAY_QUERY`, verified Bevy device feature negotiation and the same adapter/device/queue as raster. Verify transformed instances, a moving instance, hit identifiers and a disabled/unsupported control. Record requested and enabled features, limits, debug validation and actual GPU result. Use Windows Vulkan first. Evaluate DX12 and Linux separately after a passing probe. The public wgpu API and Bevy's Solari example are starting points. Their feature lists and demo behavior are not a DRIG hardware support matrix. [wgpu 29.0.4 feature definitions](https://github.com/gfx-rs/wgpu/blob/v29.0.4/wgpu-types/src/features.rs) · [Bevy 0.19.1 Solari example](https://github.com/bevyengine/bevy/blob/v0.19.1/examples/3d/solari.rs)
- Compare Solari against a small project-owned WGSL ray-query pass. Record prerequisites for material bindings, forward/deferred and view scheduling, mesh/texture access, skinned geometry, alpha-tested materials, lighting and cleanup. Use the shared abstraction that fits the first measured effect. Keep backend-specific resource ownership at the device/render boundary.
- Build BLAS per stable mesh/topology revision, sharing immutable geometry across instances. Build/update a TLAS from active static scenery and dynamic transforms, with stable instance IDs and mappings to material and primitive IDs. Preserve off-screen coverage around the car and route while budgeting the admitted scene. Respect authored LOD/visibility, transform handedness, sidedness and masks. Source helpers, shadow proxies and secondary render surfaces require explicit admission decisions. [Scenery placement and LOD](TRACK_LOD.md)
- Track wheels, moveable props, deformed body vertices, detached parts and cockpit skinning separately. Compare the cost of each supported update strategy with rebuilds on the pinned backend, and validate bounds and shape after impact. Retire stale structures after GPU completion. On restart, replay, Flashback or streaming replacement, verify that effective transforms and instance revisions match the rendered scene. Hold fences, foliage, glass and particles to explicit per-material policies.

**RT1 gate.** GPU readback verifies ray hits and miss cases. One loaded route and a moving car pass independent ray-vs-raster geometry and ID checks before and after a camera cut and damage/rewind. Report BLAS/TLAS build/update time, VRAM and peak scratch allocation. A missing feature or exhausted budget leaves a playable raster frame.

### RT2. One-bounce paint reflections

1. Produce roughness-aware reflection rays from raster-visible paint receivers. Reuse existing normals, source paint response, probe/sky inputs and material IDs, and check off-screen barriers and other cars. Begin with opaque hits and an explicit probe fallback for unresolved coverage and misses. Compare against the dynamic reflection path in `car_reflections.rs` at the same pose and exposure.
2. Record hit distance and normal, hit identity and roughness, receiver depth and motion plus confidence and disocclusion. Use bounded temporal accumulation and edge-aware spatial filtering for noisy radiance. Check thin geometry, wheels, rapidly moving opponents and probe handoff. Composite in HDR with the existing material contribution weighed once. Verify scene-wide energy and color before adjusting artistic settings.
3. Enable the effect through the normal settings path only after the hardware and visual gate. Qualify cutout hits, glazing, and semi-transparent smoke separately. Keep raster draw order for forward transparency where the ray pass has no tested counterpart. Evaluate contact shadows, track reflections or limited indirect light as distinct later effects with one measured comparison each.

**RT2 gate.** Motion pairs show the intended off-screen contribution on different cars and tracks without trails, pop between LODs, or an overall lighting shift from duplicated probe energy. The raster fallback covers each unresolved case. Publish support per tested backend/adapter with CPU and GPU cost by pass, and preserve the ordinary default.

## Path tracing

### PT1. Accumulating reference

- Add a paused, fixed camera capture mode using the RT1 ray scene and exact snapshot used by the raster comparison. Start with opaque materials, environment and source direct lights. Extend to linear textured paint/diffuse/metal, emissive signs and lamps and hit-material normals. Implement next-event estimation and BSDF sampling with multiple importance sampling, material-driven bounces and weighted Russian roulette. Validate first on project-authored scenes with known light transport, including an opaque white-furnace material check and direct/emissive/indirect controls.
- Record sample count, bounce limit, seed and scene revision. Compare independent seed runs and increased sample counts in linear HDR, checking both convergence in selected regions and the absence of systematic material or light errors. Derive higher-sample budget from those measurements. Invalidate accumulation on camera, geometry, material, light/time, resolution or mode changes. Save HDR before grading and a normal display transform for like-for-like inspection.
- Check how the original scene inputs map to energy in a path integrator. Identify baked AO, probe/cubemap light, artist-authored source fill, light cookies and emissive materials. Prevent these from counting the same energy as sampled illumination. Derive shared rules with day/night controls. Document remaining approximations in cockpit, glass, vegetation, water and volumes, and identify which capture regions depend on them.

**PT1 gate.** Repeated captures converge on supported materials in synthetic tests and on matched day and night race snapshots. Independent rerenders recover consistent hits, radiance and accumulation resets. A run exposes unsupported material/volume coverage in the receipt. The reference measures the proposed lighting model and can be compared to ordinary graphics for diagnosis.

### PT2. Real-time feasibility and denoising

- Compare a low-sample, limited-bounce mode to PT1. Start with camera motion, then a moving car scene, then a full grid. Measure temporal variance and disocclusion in dark cockpit, paint, thin fences, crowds, smoke and night signage. Prefer a vendor-independent denoising baseline and reuse validated auxiliary buffers, while keeping temporal state scoped to each view and effect.
- Evaluate DLSS Ray Reconstruction only after measuring the SDK input contract on this engine. Audit noisy color, material and geometry guide buffers, motion, depth, normals and roughness, hit-distance variants and shader/resource semantics against the selected SDK. Compare it as a separate reconstruction pipeline against the denoiser baseline. Ensure no incompatible second DLSS pass or accidental display-space filtering. [NVIDIA Ray Reconstruction programming guide](https://github.com/NVIDIA-RTX/Streamline/blob/main/docs/ProgrammingGuideDLSS_RR.md)
- Qualify replay and transparent composition with the same supported material scope. Release a driving mode only if representative hardware sustains the measured budget and HDR/motion checks. Otherwise keep the reference capture mode, with real-time experiments independently gated.

**PT2 gate.** Publish reproducible motion pairs against PT1 and raster, with dynamic racing, stable temporal output, a defensible GPU and VRAM budget and plain description of covered material families. Validate fallback through the real menu. Decide the supported GPU tier and preset after measurements.

## Acceptance matrix and measurements

| Representative matched scene | Inspect in motion and in selected stills |
| --- | --- |
| Donington day, Lacetti, multiple turns | Antenna, REMUS, rear heating lines, front/rear pane overlap, road texture/marks, grass, chase and cockpit |
| Detroit, mixed field in tyre smoke | Fine fence and off-screen structures, headlights and glass, particle ordering and lateral camera motion |
| Shibuya night, damaged BMW and Supra | Intact and damaged panes, paint and lenses, rear markers, dark cabin, emissive signs, dense smoke |
| Le Mans sun and night transition, full grid | Clear and shadowed facade, crowd, bright sky, lit road, lamps, cars visible behind the player and frame-time spikes |
| Istanbul and Jarama, registered daylight views | Fence/background, distant scenery, road and lane markings, windows and grandstands, overlap with the accepted regional masks |

- For each stage, pair identical output size, scene state and graphics settings. Capture actual moving clips through several turns plus static, restart, cuts/replay and resize controls. Provide full-frame visual pairs and measured results for sky, road, scenery/crowd, lamps, rear body, glass/cabin and other bodywork separately. Use the 59-mask day suite to check the unchanged raster path against the accepted 56/59 baseline and preserve the existing exceptions. For optional new lighting, compare against raster and PT1 and report intentional lighting changes by region. [Ordinary graphics acceptance](ORDINARY_GRAPHICS_PARITY.md)
- Measure CPU and GPU p50/p95/p99 frame times, presented frame times, 1% lows, input/output extent, VRAM and first-use/resize stalls. Separate scene render, reconstruction, acceleration builds/updates, ray passes and denoising. Use warmed repeated runs plus a cold run, with vsync/limiter configuration and capture overhead recorded. Fixed virtual FPS controls frame selection. Real presentation traces establish performance.
- Start measurements at 1080p, 1440p and 4K on the already qualified RTX class. For hybrid RT, exercise a supported non-NVIDIA ray-query device before claiming vendor portability. Check a device without ray queries and a package without the SDK, plus the ordinary desktop and Android build paths. Qualify settings and compatibility per platform. Use 16.7 ms at 1440p as an initial total-frame target for a playable preset and publish measured pass budgets after the baseline. Neither a static screenshot nor an estimated FPS qualifies a preset.

## First implementation changes

1. Capture the ordinary and native DLAA frame-resource layouts before changing the renderer. Submit the extent/history audit with same-size regression evidence.
2. Add fixed Quality behind the optional native integration, then validate actual dispatch, accepted DLAA behavior, fallback and visual pairs. Share the results before enabling further modes.
3. Run the independent RT1 triangle probe and publish the adapter/backend and scene data decision. Keep the shared scene implementation in review with the reflection and cockpit owners. Record affected shared files and decisions in the graphics log.
4. Qualify the shared ray scene, then the hybrid reflection. Reuse that scene for PT1, with separate review gates for denoising, Ray Reconstruction and any live Path Tracing preset.
