# Tyre smoke — port

15 October 2026, Claude Code. Implements the original kickup smoke recovered in
[TYRE_SMOKE_RESEARCH.md](TYRE_SMOKE_RESEARCH.md) for the player and every AI opponent.
Presentation only: it reads vehicle state and never feeds physics.

## Code

- `grid_tools::tyre_smoke`:
  - Shipped data: `read_xml` (binary or plain XML), `parse_system` (every
    `effects/particle_systems/*.xml`), `parse_kickups` (`particleMaterials.xml`
    `<kickup><dry>`), `parse_surface_particles` (`surface_materials.xml` token → PARTICLE),
    `load_textures` (`effects/textures/pfx_textures.pssg`).
  - `Library`: every K_* system named by a kickup material, keeping only the smoke-textured
    emitters (SM33, SM33_dark, SM38, Wisps08_32, Wheel_spin). Mud, grass, stone and sand
    bits are left to ground effects, as agreed with that session.
  - `CarInput::read`: per-wheel token, contact point, spin, load, wheel+AC, wheel+FC,
    wheel+148 and steering words, plus car pose, velocity, speed, mass, handbrake and
    body+1008.
  - `Smoke::tick`, the driver: slip, rear spread lift, system choice, reverse slot,
    intensity, budget and distance level of detail, material respawn and time reset.
  - `Pfx`, the particle runtime: held systems, births by age, rate/speed live control,
    shapes, divergence cone, inherit, gravity, linear drag, angular drag, age curves,
    frequency atlas frames, original LCG.
- `grid_formats::texture::read_named`: reads chosen PSSG textures and
  accepts uncompressed `ui8x4` (`Format::Bgra8`, written as an A8R8G8B8 DDS). SM33,
  SM33_dark and Wisps08_32 use it.
- `grid-app/src/tyre_smoke.rs`:
  - Loads textures at runtime from the install; nothing is copied into the repository.
  - Advances the simulation once per successful physics tick (player and opponents).
  - Draws all smoke, the tyres' and the engine and contact smoke drawn with it, as one
    alpha-blended mesh: camera-facing quads, or quads in the plane of the wheel for
    Burnout_circles, without shadows. The textures are the layers of one RGBA8 image
    (the one of 128 x 128 is enlarged to 256); the vertices' u carries the layer.
  - Orders the quads as the original (TYRE_SMOKE_RESEARCH.md §4.2 point 12): by the slot of their
    emitter, in a slot the newest first (`Slots`, `in_order`). Nothing that is seen changes its
    place. Until 30 December 2026 there was one mesh per texture, sorted by the distance of its
    middle, and a whole layer could jump over another in one frame.
  - Fades every sprite near the camera as the original does (nothing at 0.55 m, all from 1.7 m;
    TYRE_SMOKE_RESEARCH.md §4.2 point 11). `GRID_SMOKE_NEAR=0` turns it off for comparisons.
  - Shows the smoke between two ticks where the cars and the camera are drawn (`Smoke::show`);
    `GRID_SMOKE_BETWEEN=0` turns it off. A film above 60 frames a second shows it with
    `GRID_CAPTURE_BETWEEN=1`.
- `main.rs`: module registration, plus the validation flag `--handbrake FROM_TICK`
  (scripted handbrake from that tick on).

## AUTHORED (not recovered)

- **Material** (since F644): an unlit material whose fragment (`tyre_smoke.wgsl`) applies the
  original particle light (TYRE_SMOKE_RESEARCH.md §8): ball-shaped corner normals, the wrap term
  `saturate((1 + N·sun)/4 + 1/2)`, the track's `pfx_suncolour`/`pfx_ambient` (fakelight
  `pfx_unlitambient` for the Wheel_spin rings), used as they are: products of display values that end
  at white, before exposure and grade, without fog. In Le Mans they follow the race's clock
  (`daynight.xml`). Until row 769 one scalar per pixel fitted them to the scene's sun, ambient and
  environment map, which made smoke at night too bright. Point and spot lights no longer light the smoke, as in the original. The birth light
  sample is always 1: the smoke does not read its grid, `route.clm`, yet. Until F644 the smoke was
  scene-lit per pixel (roughness 1, reflectance 0); an earlier unlit trial with the data colours
  looked sooty (`handbrake-lock-250.png`).
- **Reduced buffer** (since F645, `smoke_reduced.rs`, SMOKE_RENDER_COST.md "Reduced smoke
  buffer"): where G329's automatic replay runs and sprites are drawn, the smoke draws at half
  width and height and is composed over the scene, as the original's `pfx_half_smoke`, with its
  soft fade (alpha × saturate(2.5 × metres in front of the reduced depth)). AUTHORED: half rather
  than the original's quarter per axis; the near rather than the far depth bound; edges resolved by
  a depth-weighted compose instead of the original's full-size edge redraw. The full-size replay
  (first frames, fallbacks, explicit diagnostic policies) has no soft fade.
- **Data colours** are treated as display-referred (sRGB) and converted to linear vertex
  colours.
- **Alpha scale:** particle alpha = age alpha × the driver's frac copied at birth. The
  renderer's use of frac is inferred.
- **Update rate:** the driver and particles run at the 62.5 Hz physics tick, not the display
  frame rate.
- **Particle pool cap** is 12000 (config.xml `totalParticles`). The executable does not read
  that name; its own pool limits are unknown.
- **RNG seed** for the original LCG.
- **Simplifications:**
  - The contact point uses the port's wheel centre (anchor + deformation + axis·travel)
    minus radius (+E0).
  - The hit-material height (+A4) is not added.
  - The car-local frame is not offset by body+1630.
- **Not modelled:**
  - The drift mode of rivals (car+0x65: rate ×0.15). `Drift_effect` runs in every race, as in
    the original ([research](TYRE_SMOKE_RESEARCH.md) 3.2).
  - Wet kickup (the original never parses it).
- **Stopped systems:** emitter-relative particles (Burnout_circles, 0.2 s life) vanish with
  their stopped system.

## Validation

All runs use renders under `local/tyre-smoke/renders/` (private), with chase camera and
body contacts/events/deformation enabled.

**Asset test `launch_and_lock_emit_smoke_reproducibly`** (headless Lacetti, wheel order RL,
RR, FL, FR):
- Full-throttle launch: only the front wheels smoke (slip to 7.8 m/s², rate to 4.1×,
  ~300 particles). Two runs are identical.
- Full lock plus handbrake at speed: the rear wheels smoke, with rates capped at 5×.

**Renders:**
- `launch-100.png`: faint front-wheel smoke at 60 km/h. The player's front-drive Lacetti
  uses `K_Tarmac_Front`, which has only two small Initial_cover emitters. The first run
  showed dark streaks on the road from quad shadows; particles no longer cast or receive
  shadows (`launch-100-noshadow.png`).
- `handbrake-lock-250.png` / `handbrake-lock-225-lit.png`: steering 1, throttle 1,
  handbrake from tick 190. The car spins with a rear smoke cloud (rear slip 8.7–13.6 m/s²,
  rate at the 5× cap, 329 particles).
- `race12-start-330.png`: 12-car start. The player shows faint front smoke; AI front wheels
  have no tarmac smoke, as in the original.

**Windowed 12-car race** (GRID_AUTOPILOT, 11 opponents with characteristics, 3600 ticks):
- 57.6 s of simulation in 58.6 s wall time (real time).
- Smoke from the player and AI cars, up to ~100 particles.
- No slab-allocator errors after the empty-mesh fix (the first renders logged
  `Use-after-free` from zero-vertex smoke meshes; each mesh now keeps one transparent
  degenerate quad).

**Checks:** full workspace tests including asset tests, 290 passed; Clippy `-D warnings`
clean.

Not compared side by side with the running original. Owner feedback on look and density is
needed.


## Bounded grouped-direct boundary control (G274)

`--smoke-boundary grouped-direct` is default-off and restricted to the existing
mapped Detroit stock-car GroundFirst120-frame fixture, with CT disabled. It isolates
five existing smoke groups before batching, validates prepared spans, suppresses
their ordinary main-phase ranges, and replays their original commands after normal
main transparency into the same scene colour/depth/MSAA attachments. It restores
all retained keys/ranges/draw IDs unconditionally. Materials, shaders, meshes,
source emission and simulation remain unchanged.

A success marker executes only after the real material draw succeeds; render Ok
without markers cannot certify coverage. Every expected screenshot is registered
before readiness checks and must carry matching Extract entity/frame/tick through
barrier, preparation, replay and restoration. All120 rows and original PNG joins
plus a flushed sidecar gate the final capture. Missing stages, skipped draws,
duplicates, mixed batches and partial errors reject while restoring surviving state.

357 tests and Clippy pass. A new baseline executable completes both same-build
GPU arms with matched source traces/camera/geometry/phase sort state. All120 mapped
rows restore exactly; one to four successful batch heads cover five logical groups.
This counts encoded commands, not positive smoke fragments or GPU completion.

51 of120 sequence frames match exactly. The largest difference is0065:9434pixels,
maximum channel82. Native paired review shows its conspicuous driver safety net
becoming naturally attenuated by the cloud.0074 and0090 remain pixel-exact; the dark
wheel rings at0090 remain unresolved. Final405pixels differ, channel maxima40/41/42,
alpha unchanged. No universal tolerance or explanation for every residual is assumed.

This admits the transaction and the local0065 occlusion improvement. It does not
implement colour/transmittance accumulation or the original reduced-resolution
compositor, fix BMW glass/lenses, change defaults/playable launchers, or establish a
performance gain. A separate exact BMW profile is needed. Private evidence and all
actual hashes are retained in `local/graphics/smoke-boundary01/` and G274.
