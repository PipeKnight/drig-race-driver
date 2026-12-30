# Tyre smoke — research (F-SMOKE-01)

15 October 2026, Claude Code. Owner task: research and reproduce the original tyre
smoke. Sources: shipped data of the purchased installation (read only) and static
analysis of the hash-identified private analysis PE `local/compatibility/grid-unpacked.exe`
(SHA-256 `aac46a64…4f34514`, base 0x400000) with Ghidra 12.1.4 headless `-readOnly`.
No game file, Steam install or Ghidra project was modified and no running game was
touched. Decompiler output, readable copies of the binary-XML particle systems, texture
previews and helper scripts are private under ignored `local/tyre-smoke/`. This document
contains only addresses, offsets, constants and structural descriptions.

Labels: **[V]** verified in disassembly/decompilation; **[D]** shipped data;
**[I]** inference, not verified. **AUTHORED** marks port choices that were not recovered. The port is described in
[TYRE_SMOKE.md](TYRE_SMOKE.md).

## 0. Summary

- Tyre smoke is the wheel **kickup** effect. The surface under each wheel selects a
  particle material (`surface_materials.xml` → `particleMaterials.xml`) whose `<kickup><dry>`
  names a particle system; tarmac uses `K_Tarmac` (player rear), `K_Tarmac_Front`
  (player front), `K_Tarmac_open` (open-wheel cars) and `K_AI_Tarmac` (AI rear) [D+V].
- One **held** system per wheel (two slots: forward and reverse spin) stays alive while the
  surface material is unchanged; every frame the driver rescales every emitter's live
  spawn rate and speed from a slip/speed/load intensity. Nothing is started or stopped per
  frame [V].
- On tarmac all speed multipliers are 0, so smoke comes **only from slip**: the smoothed
  grip-overflow force divided by car mass, above 1.7 m/s² (rear) / 3.5 m/s² (front);
  rate grows linearly and is capped at 5× the emitter's base rate [V].
- AI cars get **no front-wheel smoke** on tarmac, and their rear system is the cheaper
  `K_AI_Tarmac` with distance level of detail [V].
- `<birth start end>` are **seconds of system age**; the driver restarts the age while the
  wheel does not smoke, so each emitter appears after that many seconds of continuous
  smoking (Lower_Burnout 0.1 s … Smoke 1 s, Wisps 1 s) and then runs until the system is
  stopped [V; intent I].
- Particles are integrated in world space (except emitter-relative Burnout_circles) with
  gravity `0.01·influence·9.81` (positive down), linear drag `0.003·influence·rangeX/100`
  per second, age-curve size/alpha and linear colour [V]. Smoke **does not inherit** the car
  velocity except the Initial_cover / Lower_Burnout / AI emitters that declare
  `inheritemitter` [V].
- No wind or turbulence acts on tarmac smoke; only K_Gravel declares a wind force [D+V].
- Limits: 80 system slots, 10 births per system; config.xml `<limits>` names do not occur in
  the executable [V].

## 1. Shipped data

### 1.1 Files

| File | Format | Role |
|---|---|---|
| `effects/particleMaterials.xml` | plain XML | per particle material: collision effects and `<kickup><dry>/<wet>` wheel effect [D] |
| `surface_materials.xml` | binary XML | `MATERIAL` → `<PARTICLE name>` link (e.g. STDR → SMOOTHDRYTAR) [D] |
| `effects/vehiclepfxconfig.xml` | plain XML | kickup speed ranges, downforce / sliding_resistance effect scales [D] |
| `effects/tunePfx.xml` | plain XML | distance LOD and front-wheel factors (commented in the file) [D] |
| `effects/config.xml` | plain XML | limits 12000 particles / 60 emitters / 40 systems; particle types → shaders [D] |
| `effects/pfx_kickup_data_set.xml` | plain XML | loads the K_* systems through `ParticleManagerPlugin` [D] |
| `effects/particle_systems/K_*.xml` | binary XML | emitter library + one system with `<birth>` entries [D] |
| `effects/textures/pfx_textures.pssg` | PSSG | 28 particle textures (dxt1/dxt5/ui8x4) [D] |

`tools/dump_particle_systems.py` (independent) writes readable private copies of the
binary-XML systems (`local/tyre-smoke/particle_systems/`).

### 1.2 Kickup materials [D]

Each `<kickup><dry>` names four systems: `effect name` (player, rear / default),
`frontWheelName`, `openWheelName` and `AIName`, plus `multipliers high medium low
static rate speed` and `special tyreslip downforce`. Only `dry` blocks carry kickup data
for the tarmac family (damp/wet tarmac particle materials have none).

| Particle material (surface codes) | systems | high/med/low/static | rate, speed | tyreslip, downforce |
|---|---|---|---|---|
| SMOOTHDRYTAR (STDR, SHTR), ROUGHDRYTAR (SHRT, RTDR), TARMAC, TARM_GEN, CONCRETE, ROADMARK | K_Tarmac / _Front / _open / K_AI_Tarmac | 0 / 0 / 0 / 0 | 1, 1 | 1.0, 2.0 |
| DUSTDRYTAR (DTDR) | same | 1 / 1 / 0 / 0 | 1, 1 | 1.0, 2.0 |
| RUMBLE | same | 1 / 0.5 / 0 / 0 | 1, 1 | 1.0, 2.0 |
| DIRT, gravel family | K_Gravel / K_AI_Gravel (LIGHTDRYGRAV: K_AI_LightDry) | 1 / 1 / 0.5 / 0 | 1, 1 | 1.0, 1.0 |
| grass family | K_Grass / K_AI_Grass | 0.5 / 1 / 0.5 / 0 | 1, 1 | 4.0, 1.0 |
| SPRK (rim on tarmac) | Wheel_Rim | 2 / 1 / 1 / 0 | 1, 0 | 0.0, 1.0 |

So on tarmac the speed multipliers are zero and smoke comes only from the tyre-slip
term; dust tarmac and rumble strips add a speed term. Grass and gravel select dirt
systems (out of scope here: dirt kick-up belongs to the ground-effects work).

`vehiclepfxconfig.xml` kickup speed ranges [D]: high ≥ 15, medium 10–15, low 4–10,
static < 4 (m/s [I]); `downforce effect 1.0`, `sliding_resistance effect 1.0`.
`tunePfx.xml` [D]: ignoreDist 400, max 0.7, min 0.2, reductionDist 100, frontWheel 1.0,
frontWheelAi 0.75, maxParticlePeak 100 (meanings as documented in the file's comments).

### 1.3 Tarmac smoke systems [D]

`K_Tarmac` has eight emitters (all `sprite`, `InverseView` billboards, particle type
`smokeHalf` → shader `pfx_half_smoke`, lit stream, except Burnout_circles):

| # | name | texture | rate /s | life s (var %) | speed (var), divergence ° | size start→end, type | alpha start/mid/end, in/out | colour start→end | forces | birth start–end | relPosition |
|---|---|---|---|---|---|---|---|---|---|---|---|
| 1 | Smoke | SM33 | 12 | 3 (33) | 1 (0.5), 108 | 0.4→2.0 quadDecel, var 75 | .38/.79/0, .2/.5 | .50 .52 .54 → .47 .49 .50 | grav −1, drag 100/400 | 1–3 | −.35 .2 −.4 |
| 2 | Initial_cover | SM38 | 26 | 1 (40) | 1 (0.5), 40, inherit .34 | 0.2→0.4 cubicDecel | 0/.31/0, .01/.1 | .38 .40 .41 | grav 20, drag 100/2000 | 0.5–1 | −.1 .1 −.2 |
| 3 | Wisps | Wisps08_32 (2×2 atlas, frequency) | 3 | 6 (33) | 1 (0.5), 26 | 0.5→5 linear | 0/–/0, .5/.25 | .44 .46 .47 | drag 100/500 | 1–4 | 0 .2 .1 |
| 4 | Smoke_effect | SM33_dark | 24 | 2 (50) | 2 (1.5), 154 | 0.22→2 cubicDecel | 0/–/0, .1/.5 | .46 .48 .50 → .38 .40 .41 | drag 100/1000 | 0.5–6 | −.7 .7 .5 |
| 5 | Drift_effect | SM38 | 28 ×2 | 0.2 (50) | 2 (1), 15, inherit .77 | 0.22→1.2 cubicDecel | .39/.84/0, .05/.1 | .49 .50 .53 → .44 | drag 100/5000 | 0.75–3 | −.4 .7 .8 |
| 6 | Burnout_circles | Wheel_spin | 20 | 0.2 (50) | 0 | 0.4→0.3 cubicDecel | default/–/0, .1/.1 | .77 → .66 | angular drag; spin −1080°/s; parentRelative | 0.2–3 | .05 .3 0 |
| 7 | Lower_Burnout | SM38 | 36 | 0.1 (40) | 0, 40, inherit .65 | 0.1→0.3 cubicDecel | .13/.46/0, –/.04 | .45 .49 .51 | grav −20, drag 100/1000 | 0.1–2 | 0 .1 −.2 |
| 8 | Initial_cover | SM38 | 28 | 1 (20) | 2 (1), 79, inherit .34 | 0.3→0.6 cubicDecel | 0/.69/0, .1/.8 | .38 .40 .41 | grav 30, drag 100/2000 | 0.2–0.5 | −.2 .1 −.2 |

Burnout_circles is `basicDepthAlphaBlendHalf`, `HorizonAligned`. Its birth has `relOrientation`
0 0 90 and its particles ride on the emitter, so its rings stand in the plane of the wheel (§4.3),
not flat on the ground as this text said until 29 December 2026. From behind the car they are seen
edge-on. The other births turn too: 1 and 3 by −10 0 0, 2 and 8 by −90 −60 0, 4 by 60 0 0, 5 by
20 0 0, 7 by 0 90 45. In `K_Tarmac_open` the rings have no `relOrientation` and lie flat.
`K_Tarmac_open` (open-wheel cars) is the same layout with lower alpha and rates and
earlier birth starts; `K_Tarmac_Front` has only the two Initial_cover emitters (0.5–1
and 0.2–0.5); `K_AI_Tarmac` has three cheaper emitters (Smoke 0.1–0.5 with inherit 0.78,
Wisps 0.2–4, Initial_cover 0–0.5).

Textures [D]: SM33, SM33_dark and Wisps08_32 are `ui8x4` 256², SM38 and Wheel_spin are
`dxt5` 256², all with full mip chains. Colour channels are near white; the smoke shape
is in alpha. Wisps08_32 is a 2×2 atlas of four wisp shapes.

## 2. Loaders [V]

- `0x5BBDC0` parses one `PARTICLE`; its kickup loop reads only the `<dry>` child (wet is
  never parsed). Record (0xF4 bytes, copied by `0x5E20C0` into material+0x130): names with
  presence bytes (front +0xB4, open +0xB5, AI +0xB6), fadetime, tint, multipliers
  high/medium/low/static/rate/speed, tyreslip, downforce.
- `0x66A020` parses `vehiclepfxconfig.xml`; the kickup speed-range **max** attributes go to
  +0xC6C (static 4), +0xC68 (low 10), +0xC64 (medium 15). `downforce effect` (+0xC70) and
  `sliding_resistance effect` (+0xC74) have no readers besides the parser.
- `0x66FA80` (secondary base mgr+4 of the vehicle PFX manager, constructor `0x66F940`,
  vtable 0xCEA358) parses `tunePfx.xml` into mgr+0x234..+0x24C; constructor defaults
  (`0x67C9B0`) 200/0.5/0.1/40/0.75/0.5/200 are overridden by the file.
- Particle library: loader `0x8ABC20`, emitter defaults `0x875620`, `<emitter>` parser
  `0x8A49A0`, `<System>` parser `0x898EB0`. All angles are degrees. The strings
  `totalParticles`/`totalEmitters`/`totalSystems` do not occur in the executable.

## 3. Kickup driver

Call chain [V]: VehiclePFXManager update `0x6758B0` → per car `0x6587A0(body, car, wheel
states, …, dt, distance)` → per wheel inputs `0x6574F0` (wheel = body+0x1990+i·0x150) →
per emitter intensity `0x6358B0`.

### 3.1 Inputs per wheel (0x6574F0) [V]

- **slip** = wheel+0xAC / mass (body+0x15A0; 1/1700 if mass ≤ 0). wheel+0xAC is the 0.1 s
  low-pass of wheel+0xA4, the grip-overflow force `clamp(|F|/grip − 1, 0, 1)·grip` [V; the
  port computes both in `vehicle_force.rs` / `vehicle_propulsion.rs`].
  - ×2 when the handbrake byte body+0x1640 and the wheel's handbrake byte wheel+0xFC are set.
  - Rear wheels (anchor z ≤ 0) add `|wheel+0x148|·0.2·2.2·max(0, (body+0x1008 − 0.12)·2.0833
    − 0.17)` (2.2 = mgr+0x224, 0.17 = mgr+0x228).
    The function's own debug text names them [V]: wheel+0x148 is "Sideways Vel", body+0x1008 the
    rear "Slip Angle". So the term belongs to slides and is zero in a straight launch.
  - `0x6587A0` then lifts every rear wheel below `max − half` by `half = (max − min)/2` of
    the rear slips.
- **load** = wheel+0x138; **speed** = body+0x1648 (same for all wheels); **velocity** = body
  linear velocity (emitter inherit velocity).
- **material** (state+0x174) is updated only while the wheel has contact (wheel+0xC0 and
  +0xC8 non-zero); a blown tyre with sparks hardness > 0 switches to another lookup [V;
  rim sparks I].

### 3.2 Intensity (0x6358B0) [V]

Thresholds are manager constants without XML source: rear lo 1.7 / hi 9.5, front lo 3.5 /
hi 9.0 m/s².

```
loadF = L < 1000 ? L·0.001 : (L > 2500 ? 1 + clamp((L − 2500)·0.002, 0, 1) : 1)
slipT = tyreslip · max(0, s − lo)
frac  = clamp((s − lo)/(hi − lo), 0, 1)
(band, t) = 0x67C590(speed): <4 → (0, v/4); <10 → (1, (v−4)/6); <15 → (2, (v−10)/5); else (3, 0)
spdT  = band 0: static·t | 1: lerp(static, low, t) | 2: lerp(low, medium, t) | 3: medium
        (the `high` multiplier is never used)
lodF  = player: (budget + 1)/2;  AI: d ≤ red ? max − (max − min)·d/red : min  (×3 if car+0x64)
frontF= rear 1; front: player frontWheel, AI frontWheelAi
rate  = min(baseRate·(spdT·loadF + slipT)·k.rate·frontF·lodF, 5·baseRate)
speed = clamp(baseSpeed·(spdT + slipT)·k.speed, 0, 2·baseSpeed)
emitter frac (+0x224) = clamp(frac + spdT, 0, 1);  emitter inherit velocity = body velocity
```

- Without contact (wheel+0xC0 = 0) rate and speed are 0. Emitters with base rate ≤ 0 are
  skipped.
- **`Drift_effect` runs in every race.** The driver means to allow it only on rear wheels while the
  drift object at mgr+0x90 has an entry for the car. It asks for the emitter's number (mgr+0x94) and
  whether there is one (mgr+0x98) right after it takes a system (`0x65906D`), and the search
  (`0x882FA0`) walks the emitters born so far. A new system has none, so the answer is always no and
  the condition never applies [V]. Seen in a recorded start in Washington: from 0.75 s of system time
  on, 140 particles a second from each rear wheel, up to 26 living ones each, growing from 0.32 to
  1.2 m. DRIG left this emitter out until row 796.
- car+0x64 is the choreographer's `tyre_smoke` flag [V]: the runner 0x408E50 clears it on every
  car each step, the running event's update 0x401690 sets it on its own car. Ported as
  `ai_pacing::Field::smoking`.
- With mgr+0x90 active, AI cars with car+0x65 get rate ×0.15 and frac ×0.6 [V].
- The per-particle copy of frac (particle +0x6C, taken from emitter +0x224 at the spawn)
  multiplies the particle alpha [V: `0x8A9CC0` writes `particle+0x6C · age alpha` into lane 3
  of the colour]. The rate and the alpha both grow with s − lo, so the density of the cloud
  grows with its square.
- System time is reset to 0 whenever an emitter that already exists has a live rate below
  0.001 (`0x65A3DA`), except under a wheel without contact: there the rates are set to 0 and the
  time runs on (`0x65A240`, `0x65A3FD`). A held system at rest therefore has the emitters whose
  birth starts first and waits with the others.
- Checked against the recorded San Francisco race: the first smoke of two rivals shows the three
  emitters of `K_AI_Tarmac` 0, 1 and 3 frames apart (births at 0, 0.1 and 0.2 s), so the clock of a
  car on the grid stands at 0.
- **downforce** (`special downforce`, material+0x220) is never read in this chain; fadetime
  is reachable only on a path whose guard fields are always 0 [V].

### 3.3 Budget and distance [V]

- `budget = 1 − min(|change|/maxParticlePeak, 1)`; the change is the number of living particles
  after the last update (+0x398) minus the number after the one before (+0x39C). The manager's
  update copies the length of its particle list there after every step (`0x8AEC91..0x8AECB0`), so
  births that deaths make up for cost nothing. A rising budget moves half-way per frame, a falling
  one applies at once.
- Effective ignore distance = ignoreDist·budget (cars farther from the camera have their
  effects stopped, `0x6298D0`); effective reduction distance = reductionDist·budget.

### 3.4 System choice (0x658F45..0x659001) [V]

| Wheel | Car | System |
|---|---|---|
| front, material has frontWheelName | player | frontWheelName |
| front, material has frontWheelName | AI | none |
| front, material has AIName but no frontWheelName | AI | none |
| rear, material has AIName | AI | openWheelName if open-wheel and present, else AIName |
| any other | any | openWheelName if open-wheel and present, else effect name |

Open-wheel = body+0xEDA8 ≠ 0 [I]. Two slots per wheel: reverse when wheel+0x104 ≤ −0.02.
Systems are created held (`0x8A99C0`), released with `0x886840(fx, 1)`, and respawned only
when the material changes.

**Who smokes at a start.** A rival's front wheels never smoke on tarmac, so only rear-driven
rivals (BMW 320si) smoke at a launch, not front-driven ones (Lacetti). The original's Donington
field mixes both. With the same `touring` field DRIG's start matches the owner's recording at
1.10, 1.61, 2.12 and 2.63 s of race time; with 11 Lacetti almost nobody smokes. A test profile
without `series` or `opponent_cars` fills the grid with the player's model.

### 3.5 Placement [V; axis meaning partly I]

- Contact point in the car frame: wheel anchor (wheel+0) with the suspension travel
  (wheel+0x40), the deformation offset body+0x1650+16·i, y − radius (wheel+0xE0) and
  y + hit-material+0xA4.
- Rotation: yaw by −atan(wheel+0x2C / wheel+0x28) (steering direction [I]); Z mirrored
  (diag 1, 1, −1) unless the wheel spins backwards, so effect +Z points rearward when
  driving forward; X mirrored on wheels with local x < 0.
- The frame is car-local and combined with the effect's parent node (the car).

## 4. Particle runtime

Functions [V]: system update `0x898DC0`, births `0x898AD0`, create emitter `0x8981B0` /
constructor `0x892480`, emitter update `0x89F1B0`, spawn `0x890A10` (position `0x872DF0`,
velocity `0x873880`), particle update `0x8A9CC0`, render `0x886BD0`; create one-shot /
held `0x8A98B0` / `0x8A99C0` (80 slots), re-request `0x8A9AF0`, stop `0x882EC0`, release
`0x886840`. Random: LCG `x = x·0x41C64E6D + 0x40584C0F`, `u = (x & 0xFFFF)/65536`
(`0x869360`).

### 4.1 Births and emitters [V]

- Up to 10 births (stride 0x60). Each birth spawns its emitter once, when system age
  (sys+0x478) ≥ start; emitter duration = end − start, or unlimited if end < 0 or the
  system is held (sys+0x4D0). A per-birth flag prevents a second spawn.
- Emitter frame: rotation = birth rows (relOrientation, `Rx·Ry·Rz`, row-vector) × system
  rotation; translation = relPosition × system rotation + system translation. Emitters emit along
  local +Z. An earlier reading of 0x898B7D–0x898C9A had relPosition unrotated; five recorded starts
  (Washington, Shibuya; both rear wheels) show it turned, to 1 cm for all seven sources that differ
  in place. On a wheel, relPosition +z is therefore **behind** the contact point and +x on its outer
  side: Drift_effect (−.4 .7 .8) stands 0.8 m behind the wheel and 0.4 m inside it [V].
- Stop: hold cleared, every emitter's duration set to its current age; existing particles
  live out their life.
- Spawn count per update = floor(rate·dt + carry); `number` is a one-time burst. Particles
  of one update are spread from the previous to the current emitter position
  (frac i/(n−1), a single particle 1.0).
- Shapes (sizes are full extents): `pivot` → origin; `rectangle` → uniform point, length
  along local Y, width along X; `box` → uniform point in the box (length Y, width X,
  height Z), same code for `surface` and `volume`.
- Speed = live speed + variation·U(−1, 1); `direction="orientation"`: local +Z rotated by
  Rx(a)·Ry(b), a, b ~ U(−div, div) degrees (a square cone). `inheritemitter`: v +=
  inheritamount·emitter velocity.

### 4.2 Particle update (0x8A9CC0) [V]

1. age += dt; dies at age ≥ life (life = life·(1 + U(−var, var)/100)).
2. gravity a = 0.01·influence·(0, −9.81, 0) (absent influence = 100).
3. wind only with a wind field and a `wind` force (not in tarmac systems).
4. v += a·dt; drag if |v| > 0.01: v −= v·|dt|·0.003·influence·rangeX·0.01 (K_Tarmac Smoke
   1.2/s, Initial_cover 6/s, Wisps 1.5/s, Smoke_effect 3/s, Drift_effect 15/s).
5. position += v·dt.
6. angular drag likewise, clamped to [0, 1] per step; angle += (1 − 0.25·age/life)·ω·dt,
   ω = rate + variance·U(−1, 1) deg/s; initial angle ± initialRotationVariance.
7. Size: f = age/life; w = lerp(initial, final, F(f)) with F linear t, `cubicAccelerate` t²,
   `cubicDecelerate` 1 − (1−t)², `quadraticAccelerate` t³, `quadraticDecelerate` 1 − (1−t)³
   (names swapped against exponents). scaleVariance and growthPercentage apply only
   without scaleType. Absent sizes default to 1.
   Detail recorded on 15 October 2026 (F316, docs/GROUND_EFFECTS_RESEARCH.md §2 "Particle
   size"). Without a scaleType (code 0):
   - w = initial × (1 + v/100) × growth^⌊25·age⌋;
   - v is a whole percent drawn in ±scaleVariance at spawn;
   - the defaults are growth 1 and scaleVariance 1;
   - finalWidth/finalHeight are never read, so `-1` or K_Gravel's 4.0 have no effect.
   This port already follows the rule. The stored w/h is the **half** extent: the drawn
   quad is 2w × 2h (§4.3, F319).
8. Alpha (seconds against the varied life L): lerp(start, middle) over inTime, hold middle,
   lerp(middle, end) over the last outTime; absent values are 1 / 0 s. Colour: linear from
   start to end over life.
9. Texture frame: `frequency` atlases choose a frame once at spawn from the cumulative
   frequencies (Wisps08_32: ~97 % frame 3); UV column = frame % widthInBlocks.
   `cycle` atlases start at their first frame. The emitter update (0x89F1B0) adds rate·dt to a
   carry; its whole part advances every particle of the emitter by that many frames (0x8AB2F3).
   With `loop` the frame wraps, without it the last frame stays (V_Exhaust, AUDIO_RESEARCH.md §58).
10. `OrientationAligned` billboards take their height axis from the particle's world velocity and
    their width axis across it and the view direction.
    Rendering: InverseView billboards from the camera basis, HorizonAligned in the plane across
    the world's up or the emitter's; corners at ±w, ±h, so the drawn edge is 2 × size (§4.3) [V].
11. Near fade (`0x887507..0x88758B`) [V]: the alpha of every particle is multiplied by
    clamp((view depth − 0.55) / (1.7 − 0.55), 0, 1), in metres. The two distances are manager
    +0x1B0B78 (0.55, `0xCB0DC0`) and +0x1B0B74 (1.7, `0xCC16A4`), set by the constructor
    `0x893CC0`. A particle with alpha < 0.001 (`0xCB2294`) is not drawn.
12. Order (`0x8872A4`) [V]: the renderer draws its 160 emitter slots from 0 up and does not sort by
    distance. An emitter takes a slot when it starts (`0x882940`) from a stack that first holds
    159 to 0 with 0 on top (`0x886AB0`), and gives it back when it ends (`0x886900`), so the slot
    freed last is used next. A new particle goes before the head of its slot's list (`0x898650`)
    and the list is drawn from its head: the newest first, the oldest on top. The order of two
    living particles never changes.

### 4.3 Quad extent (renderer 0x886BD0) [V]

Recorded 15 October 2026 (F319). Static only (capstone on the hash-pinned PE, private dumps
in `local/particle-extent/disasm/`). The question was whether the stored particle size is the
full quad edge or the half extent. **It is the half extent: the drawn quad is 2 × width by
2 × height.**

- **Same struct.** Update `8A9CC0` writes width/height to particle +0x20/+0x24
  (`0x8AB458`, `0x8AB477`: initial × (1 + v·0.01) × growth^⌊25·age⌋, no factor ½) and the
  angle to +0x28 (`0x8AB2DF`). The renderer reads the same particle (`[esp+0xA4]`, from the
  list at `0x8872C3`): angle +0x28 (`0x8875CB`), width/height +0x20/+0x24 at the corners.
- **Corners.** `0x88B3DB..0x88B7EE` builds each vertex from (±w, ±h, 0, 0) (the sign from
  −0.0 at `0xCAFE50` minus the size), multiplied by the rows at `esp+0x180/0x190/0x1A0`,
  plus row `esp+0x1B0`, plus the particle offset. Only rows 0 and 1 matter (z = 0). The
  result then goes through the inverse of the node transform (3×3 cofactors over `rcpps`
  of the determinant, `0x88B1D6..0x88B2AB`), which the draw's world matrix cancels.
- **Rows = spin R × billboard basis B** (`0x88ACDA..0x88AE00`): row i = Rᵢ·B, row 3 =
  R₃·B + B₃.
- **Spin R** (`esp+0x220..0x250`):
  - |angle| < 1e-4 (`0x8875D4..0x8875FC`): identity (`0x887602..0x8876D8`).
  - Otherwise an axis–angle (Rodrigues) rotation (`0x8876F7..0x887B67`): sin/cos by a minimax
    polynomial after reduction by 2/π, rows c·eᵢ ± s·[a]× + (1 − c)·aᵢ·a.
  - Axis a = emitter +0x190, normalised once at parse time (`0x8A5D00..0x8A5D2F`, rsqrt plus
    one Newton step). +0x188 is `axisType` (random3D 0, WorldSpace 1, ParticleSpace 2,
    SpeedSpace 3, parser `0x8A5A7C`), not the billboarding type.
- **Billboard basis B** (emitter +0x84 = `billboardingType`, parser `0x8A4DBC`:
  InverseView 1, CameraFacing 2, OrientationAligned 3, VelocityAligned 4, HorizonAligned 5,
  ZAxisAligned 6, VelocityFacing 7, VelocityFacingX 8). Dispatch: jump table `0x88CC34`
  before the loop, and `cmp [edi+0x84]` at `0x888918`, `0x889233`, `0x8897D0`, `0x889D4E` and
  `0x88A8D4` inside it.
  - **InverseView** (all K_Tarmac smoke and K_Gravel Large_Stones): table entry
    `0x886FF9`: B = the camera rows copied at entry (`0x886C51..0x886CD9`) from manager
    +0x19F100/+0x19F110/+0x19F120, with zero translation. `setCamera 0x868D60` fills
    those rows from camera +0x90/+0xA0/+0xB0 (position +0xC0 → +0x19F130).
  - **CameraFacing** (`0x88AB37..0x88AC59`): d = normalise(camera position − particle),
    B = `4695B0`(d).
  - **HorizonAligned** (table `0x886E5F`): B = `4695B0`(world up). If the emitter's particles
    ride on it (`emitterRelativeParticles`, emitter +0x149, parsed at `0x8A588D`), the up vector is
    first turned by the emitter node's world rotation (`0x868940`, `0x886E9A..0x886F5B`) [V].
  - **VelocityAligned** (only `Wheel_Rim`): rows as OrientationAligned (width = to the eye × flight,
    height = flight), multiplied by diag(1, 1, speed). The speed falls on row 2, which the flat
    quad does not use, so both types look the same [D].
  - `4695B0` is an orthonormal look-at frame: up = (0, 1, 0), or (0, 0, 1) when |d·up| > 0.9;
    row 0 = normalise(d × up), row 1 = normalise(d × row 0), row 2 = d, row 3 = (0, 0, 0, 1).
    Rows 0 and 1 are unit and perpendicular even if d is not.
- **Camera rows are unit.** The race camera path `5FA440` builds its matrix from three
  rsqrt-normalised vectors (`0x5FA826`, `0x5FA959`, `0x5FAA9E`; cross products in between).
  `864770` only permutes and negates rows: (row 1, row 0, −row 2, row 3). `63A370` then
  derives the camera matrices with general 4×4 inverses (`rcpps` of the determinant,
  `0x63A7CD`, `0x63ACC7`) and stores the world rows at camera +0x90..+0xC0 (`0x63ACEF..`).
  Inverses and row permutations of a rigid matrix stay rigid, so B has unit,
  perpendicular rows.
  - [I] Other camera callers of `63A370` (`5BCDCF`, `5C8023`, `5E09BC`, `5F3F09/5F4558`,
    `63B010`, `6430B7/64311E`) were not traced. A camera with scaled rows would also scale
    the view-space depth that the near fade and LOD use, so a rigid camera is the only
    consistent reading.

Consequence: for InverseView, CameraFacing and HorizonAligned billboards, the on-screen
quad edge is 2 × the stored size. K_Tarmac Smoke (0.4 → 2.0) ends 4 m across; K_Gravel
stones (0.015 ± 70 %) are about 1–5 cm. Both ports drew the size as the full edge (half the
original) until F319.

## 5. Open

- car+0x65; drift object at mgr+0x90.
- Exact renderer use of the lighting sample (TEXCOORD1 via
  mgr+0x3880), queue classification, selected reduced-target configuration, shader
  sampling. Section 7 narrows saved blend states, depth
  substitution, resource creation and frame composition; live parity remains open.
- Whether the inherit velocity is refreshed every frame for emitters already created
  (the driver writes it per frame).
- No runtime trace of the original confirms any of this; the live game was not touched.

## 6. Evidence (private)

`local/tyre-smoke/`: `particle_systems/` (readable copies), `surface_materials.xml`,
`textures/` (DDS/PNG previews), `decomp/` and `kickup-driver/decomp/kd1`, `kd2`
(Ghidra output for 0x5BBDC0, 0x66A020, 0x66FA80, 0x898EB0, 0x6358B0, 0x6574F0, 0x6587A0,
0x67C590, 0x898AD0, 0x898DC0, 0x89F1B0 and the pfx functions in `decomp/pfx1..pfx8`),
disassembly dumps, `scripts/` (pe.py, calls.py, decomp.ps1). `kickup-driver/ghidra-copy/`
is a read-only copy of the Ghidra project made while the shared one was locked; it can be
deleted.


## 7. Reduced smoke pass and composition (23 October 2026)

This extends the earlier particle-runtime research with static renderer control-flow
and selected saved shader states. It reuses the same hash-identified analysis PE and
read-only shared Ghidra master/cache. Four additional functions were decompiled across
bounded follow-ups: `0x737D20`, `0x738920`, `0x738E80` and `0x62E350`; other links below
come from existing cached evidence or bounded disassembly. No original live GPU trace
or selected-path comparison was obtained. Function names proposed below are inferred
labels, not original symbols. This section contains independently written structural
descriptions; purchased shader programs and decompiler output remain private.

### 7.1 Saved render states [D]

The selected metadata comes from the purchased `shaderpack/shaderpack.pssg`, SHA-256
`b6b29b80397d12def9c90f5afcff9ea8f335d07da3dc81e293273b468c9029a6`.
Numeric zero booleans are disabled, rather than absent attributes.

| Saved group / pass mask | Colour source / destination factors | Depth test / write | Other saved state |
|---|---|---|---|
| `carglass` / 1 | `SRC_ALPHA / ONE_MINUS_SRC_ALPHA` | LEQUAL / on | `car_glass` layer |
| `car_light_glass` / 1 | `SRC_ALPHA / ONE_MINUS_SRC_ALPHA` | LEQUAL / on | `decals` layer |
| `car_light_pod` / 1 | blending off | LEQUAL / on | `car_layer2`, distinct from the lens cover |
| `pfx_half_smoke` / 1 and 16 | `ONE / ONE_MINUS_SRC_ALPHA` | off / off | separate alpha `ZERO / ONE_MINUS_SRC_ALPHA` |
| `pfx_compose` / 1 | `ONE / SRC_ALPHA` | off / off | separate alpha `ONE / ZERO` |
| `pfx_compose_no_alpha` / 1 | `ONE / SRC_ALPHA` | off / off | alpha writes disabled |
| `skidmarks` / 1 | `SRC_ALPHA / ONE_MINUS_SRC_ALPHA` | LEQUAL / off | skips velocity/depth, environment and shadow passes |

`smokeHalf` maps to `pfx_half_smoke` with a lit particle stream in shipped config.
Its layer flags include `halfSizePFXBuffer` and skipping ordinary Colour. Burnout_circles
instead uses `basicDepthAlphaBlendHalf`; the smoke-only state is not established for
all ground effects. The two saved half-smoke variants link the half-edge and half
fragment-program families and accept `depthmap`. Saved glass/lens depth writes also
exist in other pass masks, but this does not establish their active intact/damaged
variant, depth target or execution position.

With zero RGB/unit alpha initialization, half-smoke's separate alpha factors would
accumulate transmittance and compose's colour factors would implement
`smoke_rgb + transmittance * scene_rgb` [I]. This interpretation has strong supporting
clear arguments below, but backend clear semantics and shader arithmetic remain open.
Saved priorities (`0x70000000` for glass/cover, `0x80000000` for half smoke/compose)
are not enough to reconstruct the queue classifier or comparator.

### 7.2 Resources and dimensions [V; API format meanings open]

`0x737D20` is a particle resource/configuration callback, not the per-frame renderer.
Its config branch creates reduced colour (`+0x90`), alpha (`+0x94`), depth (`+0x98`),
temporary blur (`+0xA8`) targets and a reduced render node (`+0xAC`, copied to `+0x108`).
Shader handles at `+0xBC/+0xC0` select depth 2x/4x reduction; `+0xD0/+0xD4` select
compose/compose_no_alpha. The half-size layer handle is stored at `+0xE8`.

The callback reads configured width/height (defaults 1280/720), shifts both right by
TWO, and passes these quarter-axis dimensions to at least the first reduced-colour
target creator. The name `halfSizePFXBuffer` therefore does not establish half width
and half height. Other creator arguments reuse recovered stack temporaries; universal
per-target dimensions and active quality selection remain unverified. Creator format
enums `0xC` and `0x19` have not been mapped to backend formats.

Setup also binds separate colour/alpha/temp inputs to horizontal/vertical blur shader
families. Resource binding proves that path exists; it does not prove every frame
uses the blur branch.

### 7.3 Depth substitution and reduced accumulation [V]

`0x738920` reduces scene depth. Stage zero resolves `VelocityDepthPlugin`, obtains its
source texture through the object at plugin `+0x7C`, virtual accessor `+0x18`, and uses
the 4x shader (`+0xC0`). Later stages use the previous reduced texture with the 2x
shader (`+0xBC`). The configured default count `+0xA4=1` supports one first 4x stage;
it is not a claim about every original quality path. Sampler0 and dimension inputs
are bound before the fullscreen submission.

`0x728040` binds the final reduced-depth texture as `depthmap` for three shader entries,
including the half-smoke entry. `0x738C00` restores a full-source texture through the
same plugin object's virtual accessor `+0x14`. The distinct accessors have not been
proved equivalent resolved/unresolved depth, and the producer's contents—including
vehicle glass/lens inclusion—remain untraced.

`0x738D60` binds reduced colour at MRT slot0 and reduced alpha at slot1, sets the
viewport, passes float tuple `(0,0,0,1)` to renderer virtual `+0xA4`, then calls virtual
`+0x34` with 1. It substitutes reduced depth, submits the particle tree with mask
`0x10`, restores full depth and unbinds the two targets. This is concrete zero-RGB /
unit-alpha initialization evidence, qualified by the unresolved backend meaning of
those virtual clear calls and MRT channel handling.

`0x738E80` performs reduced-pass preparation: downsample first, conditional accumulation,
then edge-related or blur-related work under manager options. `0x728170` is edge work,
not final composition; `0x738C00` is depth restoration, not composition. Option names
are not inferred from field offsets alone.

### 7.4 Final composition and world groups [V; material classification open]

`0x72E7D0` binds reduced colour to sampler0 of its supplied shader and draws it.
`0x7390F0` is the separate composition/debug entry. Its ordinary composition branch
passes `+0xD4`, the saved **compose_no_alpha** variant, when manager option `+0x388`
is enabled. The alpha-writing `+0xD0` state must not be silently substituted for that
variant. The function also has debug-target display branches; their presence does
not mean the original was running a debug mode.

World constructor `0x5C8080` calls common layer-owner base `0x64BE80`, then installs
primary vtable `0xCE088C`. The base resolves `car_glass` into `+0xDC` but is not proved
vehicle-specific. `0xCE0880` is the secondary interface at object `+0x130`, not this
primary vtable. The frame dispatch is:

- `0x5C8370` supplies the world `+0x450` descriptor to `0x63A300`.
- That path runs preparation (`0x5C85D0`), builds a node table (`0x62E220`), performs
  additional partitioning (`0x62E350`) and enters camera/render wrapper `0x6430A0`.
- `0x63AEB0` invokes the reduced-particle preparation hook (`0x5C8570` to `0x738E80`)
  before main colour-target setup, then world-colour traversal `0x5C8A10`.

The builder maps descriptor groups `+0xB8/+0xC8/+0xD0/+0xD8` to node-table fields
`+0x40/+0x44/+0x48/+0x4C`. Producer/partition evidence narrows their meaning:

| Node-table field | Established contribution or use | Not established |
|---|---|---|
| `+0x40` | preparation passes descriptor `+0xB8` to `FERenderPlugin` | exclusive contents; car-glass membership |
| `+0x44` | preparation passes descriptor `+0xC8` to `SkidmarksPlugin` | that every item is a tyre skid |
| `+0x4C` | `0x62E350` passes its address to particle hook `0x728500`; option `+0x386` extracts the half-size layer into particle `+0xEC` | that the source or remainder contains only smoke |

`0x62E350` does not read the base car-glass handle `+0xDC`; it is not the missing
car-glass classifier. In `0x5C8A10`, exact compose calls at `0x5C8F1A` and `0x5C8FAA`
have two conditional orders: `+0x4C remainder -> compose -> +0x40`, or
`+0x40 -> +0x4C remainder -> compose`. Earlier scene submissions also occur. These
orders are real, but neither branch proves which side contains car glass or lens
covers. Startup/update plugin order in `renderPriority.xml` is not draw-pass order.

**The cockpit is drawn after the composition [V, static].** `0x62E350` moves nodes of the
layer `post_z_clear` (base handle `+0xD4`) out of the opaque list `+0x10` into `+0x38` and
out of the blended list `+0x54` into `+0x68`, and nodes of `interior_pre_pass` (`+0xE8`) into
`+0x3C`. `0x63AEB0` then runs in this order:

1. world vtable `+0x34` = `0x5C8A10`: the world, the remaining particles and the smoke
   composition (`0x7390F0`), in either of the two orders above;
2. only when the owner's byte `+0x91` is set: renderer `+0x3C` with 2 (a depth clear by the
   layer's name) and a projection with a near plane of 0.05 (`0x63A370`);
3. world vtable `+0x24` = `0x5B6DA0` to `0x62E570`: the lists `+0x3C`, `+0x38` and `+0x68`,
   that is the interior's pre-pass, its opaque parts and its blended parts.

So no cockpit surface, the windscreen included, can hide or be hidden by the smoke outside.

### 7.5 Limits and next separating evidence

The original has an explicit reduced smoke/depth/composition path; generic OIT or
forcing every smoke draw last would be authored alternatives, not recovered parity.
The following remain open:

1. Active selected-material/quality overrides for the static BMW collector route in
   section 7.6, including actual glass/cover membership in a live composed frame.
2. `VelocityDepthPlugin` production and the meaning/content of its two accessors,
   including vehicle transparent-depth contributions.
3. Backend MRT clear semantics, actual target formats/dimensions and active quality
   options; exact half-edge/compose shader sampling and near fade.
4. A live original trace/reference for the selected BMW smoke scenario and damaged /
   inside-camera variants. Static saved states are not runtime overrides.

Private source evidence is indexed in
`local/handoff/smoke-source-pass-order.md` and `drafts/smoke-source-order/` beside it;
selected purchased-state metadata is in `smoke-source-pass-order-shadergroups.json`.
Shared pseudocode caches for the four new decompiles are under the main checkout's
`local/re-cache/`. None of that proprietary raw evidence belongs in public source.


### 7.6 BMW material-to-collector bridge (static follow-up, 23 October 2026)

The property and paired-queue part of section 7.5(1) is now traced statically. This
follow-up used one further shared-master read-only decompile, `0x9CB5B0`, and bounded
assembly/type/property checks. No original live render trace was obtained. Names
assigned to recovered routines remain inferred; raw pseudocode stays private.

**Collector contexts.** `0x9CB5B0` collects car/model scene entries, beyond the
previously documented dangling-bumper branch. It creates five-word contexts: a
view-related pointer, two output-list pointers, an excluded-node array and its count.
For the observed `0x5B6E00` world call, the selected index uses descriptor lists
`+0x58/+0xF8`, other indices use `+0x40/+0xE0`, and a special nonselected path uses
`+0x130/+0xE0`. Selection compares incoming indices with manager `+0x1EA8`, with a
fallback active-slot search; it is not independently identified here as the player.
The special path checks per-object `+0x3A34`; other model/damage branches also exist.

Entry helper `0xA17430` reads `[[entry+0x3C]+0x3C]+0x4C`: nonzero selects context
`+0x08`, zero selects `+0x04`. `0xA17550` uses the same selector while filtering
subtrees/excluded entries. The collector is passed implicitly in ECX; reconstructed
call syntax can omit it, so assembly was used to verify the output pointers.

**The property owner is now identified.** Static type/property evidence establishes
this registered reference chain:

`render instance +0x3C -> SHADERINSTANCE +0x3C -> SHADERGROUP +0x4C`

| Link | Concrete static evidence |
|---|---|
| Render-instance shader reference | Attribute schema maps `shader` to ID storage `0xF5F674`; `0xBA3980` links it into instance `+0x3C` through `0xB85520`, whose reference type is SHADERINSTANCE. |
| Shader-instance group reference | Registration names SHADERINSTANCE/type `0xF5F298`; schema maps `shaderGroup` to `0xF5F294`; reader at `0xB9CFA0` links it into `+0x3C` through `0xB9D430`, whose reference type is SHADERGROUP. |
| Group type and field | Registration at `0xC7F360` names SHADERGROUP/type `0xF5F5D8`, with factory `0xBA2E00`/constructor `0xBA16A0`. Its vtable installs reader `0xBA2250` and writer `0xBA1770`. |
| Sorting attribute | Schema row `0xE547BC` binds `instancesRequireSorting` to ID storage `0xF5F5B0`; reader `0xBA2250` normalizes that numeric value and stores byte `+0x4C`. The writer emits the reverse mapping. |
| Priority attribute | Schema `0xE547C8` binds `defaultRenderSortPriority` to `0xF5F5AC`; the same reader stores its saved value at group `+0x50`. |

Thus this byte requests **instance sorting**; it must not be renamed a universal
alpha-blend flag. Saved `skidmarks`, for example, blends alpha but has this flag zero.

**The distinct template fields have a real copy bridge.** The `<nefx>` loader
`0x901740` parses `requiresSorting` into template byte `+0x114` and shifts its priority
integer left 28 bits into `+0x118`. Inside `0x900940`, instructions
`0x90132B..0x901340` copy those values into a typed SHADERGROUP target's `+0x4C/+0x50`.
The target comes from typed group lookup/cast, not an assumed matching offset. This
proves the translation exists; it does not prove that this template path runs last,
or at all, for every saved group in the selected original frame.

**Saved BMW families and group values.** A bounded read-only survey of purchased
`cars/bmw/bmw_highLOD.pssg` and `bmw_livery.pssg` finds these exact instance references:

| BMW instance ID | Saved shaderGroup reference | Corresponding family name |
|---|---|---|
| Window Glass | `#carglass.fx` | `carglass` |
| Head Lights Glass | `#car_light_glass.fx` | `car_light_glass` |
| Rear Lights Glass | `#car_light_glass.fx` | `car_light_glass` |

The last column removes the literal `.fx` suffix for comparison; it is not a live
compiler alias/variant trace. Independently, the already recorded purchased
shaderpack metadata saves:

| Group | instancesRequireSorting | defaultRenderSortPriority |
|---|---:|---:|
| carglass | 1 | `0x70000000` |
| car_light_glass | 1 | `0x70000000` |
| pfx_half_smoke | 1 | `0x80000000` |
| skidmarks | 0 | `0x80000000` |

These are saved binary attributes, separate from the NEFX integer-shift/copy path.
The BMW instances also save `renderSortPriority` as raw `00000000` (numeric zero).
That word is not absence; its inheritance/override meaning was not recovered here.
Do not silently substitute the group priority for that per-instance value.

**Position relative to smoke.** A sorting-enabled car entry takes the second queue
in its context. For the world call above this is `+0xF8` (selected) or `+0xE0`
(other/special), mapped by `0x62E220` to node-table `+0x54/+0x58`. Both families are
submitted in `0x5C8A10` before either final particle-compose call. Descriptor `+0x40`
and node-table `+0x40` are different structures and must not be conflated with the
front-end contribution discussed in section 7.4.

This supplies a static material/property/queue route consistent with the BMW glass
and lens families being shaded before reduced-smoke composition. Actual loaded
instances, later property/layer overrides, material/damage/quality selection and the
original GPU frame remain unobserved. `VelocityDepthPlugin` contents, backend MRT
clear semantics and exact compose/edge shader sampling remain separate open issues.
The result guides a source-motivated staged smoke experiment; it is not verified
pixel parity or justification to force all transparency into one global order.

Private evidence: `local/handoff/smoke-classifier-next.md`,
`local/handoff/smoke-material-bridge.md` and their adjacent draft/evidence folders.
The single additional decompile is cached as `local/re-cache/009CB5B0.c` in the main
checkout; no proprietary code or raw asset payload is included in this document.


## Skid material whitening control (G262, 24 October 2026)

Three matched new-build Derby sequences isolate the authored skid material's reflectance: absent, explicit 0.5 and zero. All 120 frame/tick manifests, sampled simulation/emission traces and recorded queue/raster state match. The absent/0.5 control is exactly equal in 117 frames and the final image; the other three frames differ at six pixels total. Those sparse residuals are reported rather than converted into a universal determinism threshold.

Native frames 70–74 now reproduce a bright white crossing of tyre strips over dark smoke. Zero reflectance removes that white component while retaining dark sharp strips. The earlier frame90 alone understated this material contribution. This demonstrates an additional authored PBR whitening cause; it does not identify every remaining contrast/ordering defect or restore the source smoke compositor.

The complete selected saved ordinary skid fragment has diffuse/normal, sun/backlight, shadow/AO and fog operations, without a direct F0/view-half-vector specular BRDF term. Its vertex eye-position input drives fog distance. This follows the selected program's arithmetic, rather than inferring absence from parameter names. A single targeted disassembly agrees with the existing cache. This is selected saved-pass evidence; live variants and upstream shadow-channel contents remain separate.

The G262 diagnostic keeps the old default and is bounded to the existing Isolated sort0/raster50 rendered baseline domain. Removal of the additional default PBR reflectance requires separate ordinary-path validation. Setting one scalar does not reproduce source normal crossfade, lighting, fog or reduced smoke composition. Private results and exact provenance are in `local/graphics/smoke-next03/` and `local/handoff/drafts/smoke-next03/visual-source-review.md`.


## Ordinary skid whitening correction (G264)

The base lit skid material now explicitly sets reflectance to zero, removing the extra authored dielectric specular lobe. Texture, alpha blending, roughness, fog, mesh, sort and raster bias remain unchanged. The historical 0.5 value remains available only in the bounded Isolated diagnostic. This removes additional whitening without claiming a complete port of the selected original shader.

A fresh full gate passes 964 tests, workspace Clippy, four unchanged simulation identities and 24 quick-soak scenarios. Two new ordinary Off sequences, neither supplying the diagnostic scalar, complete successfully with 120 PNGs each. Their actual frame/tick manifests, normalized physical/emission traces, camera and sampled phase state agree. Native frame74 confirms removal of the bright crossed strips; frame90 and the final image still show sharp dark strips through smoke. The remaining order/composition defect is open.

The recorded tick602 phase snapshot does not identify the rendering frame of each earlier PNG. The next diagnostic must join the screenshot entity through Extract, sorted phase and readback completion; request indices or callback times alone cannot establish that relationship. These captures are material evidence, not per-fragment order proof, a performance benchmark or all-track smoke acceptance. Private exact source/executable provenance and root visual review are in `local/graphics/skid-whitening01/`.


## Actual screenshot-to-phase association (G266, 24 October 2026)

The default-absent `--motion-phase-map` now admits one exact baseline Derby Isolated120-frame pilot. It records the same screenshot entity from request through first Extract FrameCount/current tick, the sorted main-view transparent phase and asynchronous readback/PNG acknowledgment. Strict bounded completion rejects missing, duplicate or nonmonotonic associations; asynchronous callbacks may complete out of order. The final capture waits for the complete flushed sidecar. No material, mesh, shader or sort treatment is added.

A fresh crate gate passes329 app tests and Clippy, followed by a baseline executable build. Two same-build sequences complete with matching physical/emission traces, camera and request manifests. The mapped case provides120 unique screenshot/Extract/phase/PNG links, actual Extract frames170..289 and ticks352..599. The global skid draw precedes all queued smoke in58 frames and follows at least one smoke draw in62. In PNG0074 it follows all five smoke groups; in PNG0090 it precedes them yet sharp marks remain. This supports a bounded priority experiment, not an ordering-only diagnosis of every visible defect.

Some empty smoke groups still queue degenerate origin quads. Queue membership alone does not establish positive fragment coverage. The CPU phase is recorded before batching, not as a GPU fragment trace or proof of the original reduced compositor.

The original pair has115/120 exactly equal decoded frames plus an exact final image; five frames differ at eight pixels total. One additional uninstrumented repeat reproduces seven of those eight mapped pixel values; frame0027's remaining point is not reproduced in that repeat. All raw values remain recorded without a universal tolerance or strict image-identity claim. Root reviewed native0074 and0090; the diagnostic does not fix their dark marks. Exact provenance, real failure attempts and the separate root admission remain private in `local/graphics/skid-phase-ledger01/`.


## Guarded ground-priority experiment (G267, 24 October 2026)

The explicit `ground-first` mode is confined to the mapped baseline Derby pilot. It changes the skid sort bias from zero to -1024, preserving raster bias50, reflectance0, alpha, shaders, geometry and emission. Every captured PNG must prove a finite strictly positive key margin and a skid rank before every queued smoke item. Ties, overflow or a failed rank reject the diagnostic; the value is not automatically retuned. Defaults are unchanged.

The crate gate passes331 tests and Clippy, followed by a baseline build and two successful same-build mapped120-frame sequences. Physical/emission traces, camera and request manifests match. Both ledgers have120 complete screenshot/Extract/phase/readback/PNG joins. GroundFirst precedes every queued smoke item in all120 rows, with minimum key margins ranging980.39453125..1083.275634765625. The control precedes all smoke in58 rows and is late in62.

All62 late-control frames change. Native0074 loses the sharp dark protruding strips while retaining the cloud. Native0090, whose skid draw already preceded smoke, is exactly equal and still contains dark wheel-adjacent rings. Of the58 already-before frames,56 are decoded-RGBA exact;0092 and0116 each differ at one pixel, maximum channel differences20 and13 respectively. These are retained as unexplained residuals, not automatically accepted as noise. The final image changes too; both native final images were reviewed.

This is a useful bounded falsification of an ordering-only explanation: order accounts for some visible strips, but cannot fix every remaining defect. The treatment also changes skid order relative to other transparent items. It neither restores the original saved ground/reduced-smoke composition nor proves positive smoke fragment coverage, all-car correctness or performance. No playable launcher or ordinary default is promoted. Exact source/executable provenance and both raw ledgers remain in `local/graphics/skid-ground-first01/`.


## Neutral colour/transmittance composition foundation (G271)

The default-off `--smoke-ct neutral` is confined to the existing mapped GroundFirst Derby pilot. It clears a full-resolution RGBA16Float layer to colour0/transmittance1 and composes RGB as C+T*scene after the ordinary main transparent pass, retaining the original RGBA8Srgb/MSAA4 target and destination alpha. All existing smoke draws remain in their main phase. Absent mode installs no extra resources, nodes or images; a small optional readiness lookup remains in capture handling.

A distinct four-pixel RGBA16Float GPU fixture checks identity, opaque colour, nontrivial half-transmittance and quarter-transmittance against exact binary16 RGB and preserved alpha. All16 words pass on the actual GPU. An additional120-row ledger joins each screenshot entity and Extract frame/tick to actual compose submission. Both original PNG ledgers remain complete. This prevents an unavailable or skipped node from passing solely because its output looks unchanged; submission evidence is still not an arbitrary-fragment trace.

The required crate gate passes336 tests and Clippy; a new baseline executable and both mapped controls complete successfully. Actual120-frame associations, physical/emission traces, camera/request metadata, relevant source membership, ranks, float32 geometry/keys and material/raster state agree. Opaque allocator IDs legitimately differ after the added probe entity; identity consistency is checked within each run rather than falsely requiring cross-process IDs to match.

The pair has116/120 exactly equal decoded images plus an exact final image. Five pixels across four frames differ. One additional absent repeat reproduces four of the five neutral alternative values; frame0056 at(1391,821) remains unreproduced. No universal noise tolerance or strict scene-image neutrality is established. Native0074,0090 and final were reviewed and are exact within the original pair; the existing dark wheel regions remain. Raw values and exact provenance are preserved in `local/graphics/smoke-ct-neutral01/`.

This accepts a bounded composition/probe/stage-association foundation only. It does not move particles, restore the original reduced-resolution compositor, identify every dark region, improve FPS or change ordinary playable settings. Active accumulation requires a separately reviewed phase/depth/format path; a second smoke camera without the main opaque depth would not be equivalent.


## Grouped-direct smoke boundary (G274; recorded here during G276)

The default-off `--smoke-boundary grouped-direct` replays the same five prepared
smoke groups after ordinary main transparency, into the same colour/depth/MSAA
attachments. A prebatch draw-command barrier keeps selected batch spans separate;
postbatch validation rejects mixed spans. Original phase ranges are temporarily
masked and restored unconditionally, including failure. A marker follows actual
DrawMaterial success; phase.render returning Ok alone cannot count as a draw.
No material, shader, mesh, emission, simulation or new smoke layer is introduced.

The original exact Derby/GroundFirst120/CTOff pilot passes357app tests and Clippy,
a fresh build and two same-build GPU processes. Every120screenshot/Extract/phase/
readback/PNG association and candidate120stage/restoration chain completes. Actual
one to four successful heads cover five logical groups; tail ranges may be nonzero
because render_range skips an entire head span. This proves encoded draw-command
coverage and restoration, not positive fragments or GPU completion.

Physical/emission/input/camera/projected geometry, sort/rank/raster and membership
controls agree.51of120sequence images are exact. Native0065 changes9434pixels
(maximum82): the bright driver safety net attenuates strongly through smoke.
Native0074and0090are exact, and the dark wheel-adjacent rings remain in0090.
The final image changes405pixels, maximum RGB40/41/42 with alphaexact; most belong
to a rear-window/C-pillar cluster, without per-pixel mesh attribution. No automatic
noise tolerance or claim that all changed pixels are explained is made.

The bounded transaction and observed local net improvement are accepted, while
BMW, damaged-car coverage, active colour/transmittance accumulation, original
half-resolution parity, performance and default/playable promotion remain open.
Exact provenance, failures and native/raw comparisons are private under
`local/graphics/smoke-boundary01/`; [G274](../log/G0274.md) records the full gate.

## Separately guarded BMW phase profile (G276)

An explicit separately guarded BMW/Istanbul0 solo practice profile adds90per-PNG
phase associations to the existing grouped-direct experiment. Derby's120denominator,
guard and boundary transaction remain unchanged. Each BMW shot must prove actual
native1920/MSAA4/sRGB/fullviewport/nooverride target state, five owned smoke meshes
and6window/3head-lens/8rear-lens source entities with stable selected material and
geometry/sort metadata. Missing, changed, culled or unready entities refuse capture.
Damage/contact/opponents must be inactive; this does not cover the owner's damaged
Shibuya drift-battle report. The required app gate passes373tests and Clippy; a fresh baseline build and
actual same-executable BMW pair complete successfully. This is a bounded diagnostic,
not a general BMW or original-compositor claim.


Each BMW arm completes90unique screenshot/Extract/phase/readback/PNG associations,
90actualview-attachment checks and1530cover records (540window/270head/720rear).
Physical/input/emission/camera/phase/geometry and selected material controls match.
The treatment completes90five-group replay/restoration chains: one prepared head
in14frames, two in65and three in11. This is encoded-command coverage, not measured
positive fragments or GPU completion. Phase ticks191..377 correspond to Extract
frames93..182 in these actual runs.

All90sequenceimages change with alphaexact. Root native0001/0053/final comparisons
show the sharp rear-glass/lens/skid ghosts attenuated; dense0053cloud completely
hides them. Thinner0001/final cloud retains the body while reducing overly sharp
cover contrast. A dark wheel swirl remains visible in0001. The worst changed
frame0001has73463pixels/max152;0053has59732/max148;the final has59590/max133.
No pixel tolerance or all-smoke/original half-resolution/FPS claim is introduced.

A separate same-executable implicit-default Derby regression retains120phase/PNG
links and120complete grouped transactions, with matched state/phase controls.
52of120sequenceimages match exactly, maximum82. Native0065retains the safety-net
improvement, while0090still contains the prior dark wheel rings. Missing Detroit
ground-cover and gamepad-mapping warnings are recorded rather than suppressed.
Playable defaults remain unchanged.

The first BMW renderer succeeded but its inherited private parser incorrectly
required deformation traces in the intentionally damage-off profile. Its result0,
wrapperfailure and sidecars remain intact. The corrected parser instead explicitly
requires empty deformation and present remaining trace families;40CPUcontrols and
a separate read-only reparse pass before the fresh pair. Two machine-idle preflights
also refused other checkout's active runs before starting an arm; none was stopped.
Source/build/reader/resource/command pins and every failure remain private under
`local/graphics/bmw-smoke-boundary01/` and `local/graphics/bmw-derby-regression01/`.

## Wheel-ring material-family distinction (G276 audit, no visual fix)

The shipped Burnout_circles/Wheel_spin emitter selects
`basicDepthAlphaBlendHalf`, mapped by config to `pfx_unlit_half_depth` with a standard
stream. Other cloud emitters select `smokeHalf`/`pfx_half_smoke` with a lit stream.
The current adapter retains texture and horizon alignment but drops this type/layer
identity and assigns all five texture groups the same scene-lit StandardMaterial.
This is a concrete adaptation mismatch. Existing Wheel_spin atlas observations are
near-white RGB with alpha shape; a filename such as SM33_dark is not evidence of
black source texels. The grouped boundary also preserves intra-smoke group ordering.
These facts provide a targeted next check, not pixel attribution of0090rings or a
proved remedy. The cached smokeHalf colour/transmittance contract must not be
silently assigned to the distinct unlit-half-depth family.

## G277: combined F568 regression (24 October 2026)

- Independent offline comparison actual-compare01/comparison.json003e6af5bda3709c07506fe1126bf37289f04dce3184beb8a4061bf34f0b8968 reparses all90/120 phases, surfaces and restoration transactions. Across G276→G277 all recorded requests/traces/camera/semantic phase+cover fields/actual Extract stamps/views and same-arm inputs/argv match. Raw pixels are not completely identical: BMW Off89/90sequence exact plus one final pixel/max9; grouped89/90+final exact(one sequence pixel/max1). Derby Off114/120+finalexact(7sequence pixels/max43), grouped113/120+finalexact(10pixels/max21). Alpha exact throughout. These unresolved differences remain evidence, not automatically noise or strict rendering equivalence. New within-build treatment has0/90 BMW exact and50/120 Derby exact/max82, retaining intended cover attenuation.
- Fresh fetch finds F5698cceee2b changes only release-state docs/log/index since compiled F5683cdbf523. Merge these docs separately without rebuilding unchanged production; all21 frozen source SHA still match after validation. Root post-validation-source-proof.json records this boundary. No old/new performance improvement asserted. Completed-capture dedup BMW0 and Derby50files/0.09GiB/errors0.

The combined baseline artifact is private `local/graphics/f568-graphics01/grid-bmw-smoke-boundary.exe` (SHA7b876cb1d673921184f75c567dee756203971001bf53ef304eeca6033a3e5233). Both paired renderers finish0 with separate exact BMW90 and implicit Derby120 guards. This validates the bounded experiment after integration; damaged/general vehicles, original half-resolution compositor and dark wheel rings remain open. Ordinary launchers were not changed.

## Capture-channel correction (25 October 2026)

The final and motion screenshot writers explicitly convert captured images to
RGB8 before saving PNG. Pinned Bevy0.19.1 save_to_disk does the same. Historical
helpers often converted those PNGs back to RGBA for comparison; their opaque255
fourth lane is CPU padding, not measured render-attachment alpha. Consequently
PNG-derived alphaexact/alpha_changed=0 statements in G271/G275/G276 do not prove
alpha preservation or coverage. The sampled files in those stages and G279 are
nativeRGB without transparency metadata. Existing RGB equality, changed-pixel
counts and maximum-channel differences remain valid. Four-lane padded mean error
is3/4 of nativeRGB mean only when both inputs have RGB plus an identical synthetic
zero-difference alpha lane; the old metrics are retained with that qualification.

This does not invalidate G271's separately recorded exact16-word binary16 GPU
probe: its four genuine alpha words were read and verified directly. Likewise,
.rgba16f cube data and typed temporal-colour sidecars retain real fourth storage
lanes, whose shader/stage semantics still need identification; they are not
implicitly opacity. The motion-depth sidecar's fourth value is authored1 and is
not alpha. Future reports record native channels and alpha_observed explicitly,
use null/unobserved for absent alpha, and reserve attachment/per-sample alpha
claims for the corresponding typed readback. No historical captures are rewritten
and no screenshot equality is promoted into source-pass alpha proof.

## G281: owned ground-skid pass before ordinary transparency

`--ground-skid-pass off|control|before-transparent` is a separate default-off
pilot. It targets the typed global persistent skid presenter, with no route/car
whitelist. Control and treatment keep stable NoAutomaticBatching on that entity;
Off installs nothing. Treatment draws its current prepared singleton before ALL
ordinary transparency, preserving native phase keys/order/ranges/extra indices.
A conditional ordinary wrapper skips only after the matching terminal stock
DrawMesh command succeeds; otherwise ordinary drawing remains. The original draw
ID is restored after rendering. Current GPU inputs, mesh/material identity,
ready pipeline and native MSAA attachments are checked every frame. Unsupported
views fall back. Positive fragments and per-PNG stage joins are not established
by the command receipts.

Admission is ordinary baseline driving/Groups/native RGBA8sRGB+Depth32Float4x,
GPU instance building, sky reflections, other phase policies off. Enhanced/DLAA,
HDR/OIT/CPU building/custom viewports and source reduced-pass parity remain open.
This changes skid order relative to foreign transparency as well as smoke; it is
not a car/lens/net or Wheel_spin fix.

The required crate gate passes407tests and Clippy. Nine serial native GPU runs
cover Detroit/STK12cars, solo BMW/Istanbul and Lacetti/Donington with five camera
changes plus reset. Physical/input/handling/deformation traces match within each
three-arm profile. Control/treatment first become ready at frame3 after two cold
pipeline fallbacks. Observed treatment terminal/restoration receipts are358/358
for Derby,218/218 for BMW and358/358 for the bounded Lacetti window. Late command
Skip is covered by CPU fixtures, not observed in these GPU runs.

Native RGB Off/Control equality is117/121 images in Derby (seven pixels across
four images, global max20),91/91 BMW,284/301 Lacetti (at most2pixels/image,
global max12). These residuals remain unresolved; no tolerance or noise
attribution is accepted. Treatment attenuates sharp ground curves beneath smoke
in viewed Derby/BMW pairs. Rear-window/lens/net ghosts remain unchanged. Lacetti
state receipts follow chase_close/far/bumper/bonnet/head-cam/close and reset to
segment1/tick0; no stale successful suppression or restoration failure appears
in the observed interval. This is a bounded pilot, not a default/playable or
whole-smoke fix. Private evidence is ground-skid-pass01, with source/executable,
current resource receipts, every raw PNG/log, native-channel metrics and failures
retained. Source material/raster/emission/simulation settings are unchanged.

### G282: real baseline window check

The existing G281 executable also passes two real Windows-target baseline BMW
runs with asynchronous pipeline compilation. Control and treatment reach120
scripted physics ticks and actual current GPU singleton readiness on native
RGBA8sRGB/MSAA4/depth4. Treatment records322 successful terminal/restoration
transactions,80 after script completion. Each owned window is closed through
CloseMainWindow only after evidence is present; both actual processes exit0.
The tick limit stops simulation but does not close the window automatically.
View fallback during window teardown is retained. No forced termination,
screenshot, live pixel/perceptual, wholetrace timing, audio-audition or FPS proof
is claimed. Enhanced/DLAA and the unresolved offscreen foreign-pixel residuals
still prevent calling this a general default promotion. No source changed for
this check; private evidence is skid-live01 and ground-skid-pass01/live-window-first01.

### G287: public native transparency composition feasibility

The next enhanced skid-replay draft has a real ordering gap: Bevy's atmosphere
pass can change scene radiance between opaque and transparent rendering, while
the draft early-skid system occupies that same interval without a dependency.
A public `try_skid.pipe(main_transparent_pass_3d)` can retain the native type-set
and its predecessor dependencies, but its first stage must return normally on
unsupported views. An actual `ViewQuery` validation skip propagates through
Pipe and prevents the native second stage from running.

Four actual CPU fixtures pass against pinned Bevy 0.19.1. They initialize the
real public native function's graph without executing its renderer; verify
exact typed membership/removal/re-addition, the actual private-equivalent
system-to-native-set dependency edge before and after replacement, an
adversarial graph without that edge, and refusal of missing/uninitialized/
zero/duplicate membership. Executed CPU continuation tests cover supported,
missing-resource, missing-view, unsupported and stale-entity cases. A real
ViewQuery-Skip negative control suppresses the second stage as expected.
Strict Clippy also passes. The prior production source prefix is byte-exact;
only a cfg(test) module was added.

These are feasibility results, not actual atmosphere, RenderContext submission,
native-DLAA or smoke-rendering validation. Production replacement still needs
reviewed render-world installation, preserved native constraints and a loud
failure path after mutation; AppExit alone is not a same-frame render barrier.
The accepted Motion configuration and the G281 baseline renderer remain intact.
Private evidence: `local/graphics/skid-native-pipe01/`.

### G288: first-frame native HDR replay integration (work in progress)

The explicit experimental native-DLAA profile uses the current HDR main colour
attachment directly at one sample, with no resolve, and requires matching
colour/depth extents, real depth/motion prepasses, native-resolution override,
main-view identity and a ready original skid pipeline. Baseline MSAA4 remains a
separate profile. Default Off installs no adapter. The native A stage uses
optional lookups and normal unit returns so unsupported views retain actual
native transparency B; retained skid masking still requires command success.

The proposed installer runs once in a dedicated single-threaded schedule before
Render, preserving the public native function's typed dependencies. A panic
inside Bevy's multithreaded Render schedule can allow dependents to proceed;
therefore it cannot serve as the postmutation failure barrier. Ordinary refusal
before mutation leaves the native function intact.

Actual first compilation exposed three API errors, corrected explicitly. The
next compile succeeded but two graph tests failed (23 passed): Schedule.initialize
moves systems AND conditions into executable storage. Reading empty/drained
conditions afterward cannot establish absence of a run condition. The corrected
proposal inspects first-frame graph systems/conditions before that move,
refuses already-built schedules, traverses typed hierarchy for membership and
uses the executable's public keyed iterator after building. Native and opaque
conditions, including ancestor sets, must both be absent. The corrected tests
use the actual Core3d base schedule and include already-built refusal.

Corrected baseline tests (26), native-DLAA feature tests (27), all 433 app
tests and strict baseline/feature Clippy now pass. Actual GPU submission,
atmosphere and smoke controls remain pending. No successful native HDR rendering or
playable/default promotion is claimed. Private evidence:
local/graphics/skid-native-hdr01 and the immutable native-hdr-composition01
packets under local/handoff/drafts/smoke-wheel-family02.

### G290: native HDR runtime and selected smoke attenuation

The guarded native adapter now runs on the actual DLAA renderer. A release
artifact from913de6c0 (`dlaa` feature only) passed three Lacetti/Donington GPU
cases and one same-Off repeat. Each exited0, saved300 native1080p frames plus
a final image, executed five camera changes and a reset, and produced identical
canonical physics/input/handling/deformation traces. Active cases installed one
native pipe retaining three original type-set edges. The actual ready skid
pipeline and current main/depth attachments used one sample and
Rgba16Float/Depth32Float. Treatment recorded359 terminal successes and restored
keys in its bounded360-call reporting window; Control recorded no replays.
The initial pipeline-cold fallback remained ordinary rendering.

Stored native RGB comparisons retain all differences:

| Pair | Exact pairs /301 | Global channel maximum | Largest changed-pixel count |
|---|---:|---:|---:|
| Off / Control |215|51|157617 at0066, local max18|
| Control / Treatment |165|116 at0048|204201 at0066, local max20|
| Off / same-Off repeat |215|51|157617 at0066|
| Repeat / Control |246|27 at0265|70235 at0267, local max14|

The same-Off repeat exactly reproduces Control in31 of the86 formerly differing
frames;215 already matched. The remaining55 Repeat/Control pairs still contain
1922785 changed pixels. Aggregate count subtraction cannot measure that
residual, and neither noise nor full image neutrality is established.

Native0049 and0054 are locally clean controls: Off, Control and Repeat PNGs are
byte-exact there. Root inspection of Control/Treatment0049 shows the two lower
tyre strips attenuating through smoke in Treatment;0054 corroborates the bounded
observation. This is useful selected visual evidence, not general car/lens or
original-compositor acceptance. The recipe deliberately omits the optional
paint material feature, so full accepted Motion material parity is still open.
Native readiness receipts are not direct NGX dispatch, atmosphere-fragment or
attachment-alpha measurement. Defaults and accepted Motion remain unchanged.

Private evidence: `local/graphics/skid-native-hdr01/`, its frozen source/build
records, four native case folders and complete RGB analyses. Executable SHA256:
`eade66da816bacbee4b0d4e85272ffd21c246e42b895e4148e07fbab98f23667`.

### G291–G292: material compatibility and the actual BMW glass/lens defect

The combined-feature c93d504b artifact (dlaa,paint-specular) built successfully
and passed strict combined-feature Clippy. Three accepted-Motion material runs
retain the canonical800tick camera/reset state and actual20-part paint bindings.
Selected0049/0054 Off/Control remain byte-exact while Treatment attenuates tyre
strips. Broad pixel residuals remain recorded and unresolved; this does not
establish global neutrality. The dedicated optional Lacetti launcher preserves
Motion. The owner correctly notes that Lacetti emits insufficient smoke for
acceptance, so subsequent checks use BMW.

Three current-artifact BMW/Istanbul450tick cases (Off, Control, early ground
replay) pass90native1080p shots each, exact canonical state and Treatment218
successful/restored draw receipts. Native0053 removes black ground curves but
leaves the rear window/frame and left rear lens floating visibly in the dense
cloud. The owner supplied this exact image and requested work on glass/lenses.
Further nativeBMW/DLAA scope expansion is deferred.

A fresh same-artifact mappedBMW90 pair then rechecks the EXISTING five-group
late smoke boundary with ground-skid-pass off in both arms. Both processes
exit0; all90actual PNG/Extract/phase links and Treatment90replay/restoration rows
pass. All1530cover records per arm retain paired properties, depth/ranks and
centres for17window/head/rear surfaces. Root native0053 inspection confirms
that grouped-direct hides the conspicuous window and lens; absent reproduces
the defect. Thinner0001/final retain a coherent visible car. Dark wheel rings
remain open. No material, light, alpha or mesh modifications are required for
this bounded observation. Actual ordinary-driving, damaged, other camera and
nativeDLAA admission remain separate work; the strict diagnostic is not yet a
playable fix.

Private evidence: local/graphics/skid-native-hdr01/accepted-motion/,
local/graphics/skid-native-hdr-motion01/,
local/graphics/bmw-smoke-current01/run01/ and
local/graphics/bmw-boundary-current01/run01/.
Current combined executable SHA256:
20e63f172f1ffdd384e4ace7967bc333de5c0b3ea594c6a1aa7c4d5dd4cc940a.

### G293: opt-in ordinary BMW boundary bridge

The new grouped-live option reuses the unchanged five-group transaction during
ordinary BMW/Istanbul0 baseline driving. The existing grouped-direct90/120
ledger and default Off remain intact. There is no screenshot-count readiness
requirement for the new Window/Image mode. Materials, light, alpha, geometry,
physics and emission are unchanged; this is an authored draw-order adaptation,
not the original half-resolution compositor.

Before masking, current main-view target/extent/MSAA/depth, five-group ownership,
prepared batches and graphics/native dependencies must be ready. The bridge
checks the actual view bind groups, simple public mesh/material prerequisites
and Bevy0.19.1 GPU preprocessing predicate (2/15 compute IDs by support mode).
Unsupported/cold frames restore ordinary draw IDs before native drawing. There
is no timer or forced synchronous Window shader compilation. Postmask failure
still requires restoration and a loud persistent error; AppExit cannot undo an
already submitted frame. First-frame shared State is inserted eagerly in both
worlds, avoiding deferred-resource installation during Extract.

Final source06 passes five focused lifecycle/installer controls, all438 app
tests and strict Clippy. Two fresh Image processes exit0 with90native1080p PNGs
plus final each. Native0053 hides the floating glass/lens; thinner0001/final
retain a coherent car. All197 recorded rows match exactly within six ordered
families, and all90 request metadata rows are byte-exact. Global inter-family
stdout order differs and remains recorded. The observer now compares typed
ordered families without sorting/deduplicating/deleting values; it also rejects
immediate fatal replay diagnostics even after an earlier success. This is not
per-PNG GPU-stage association, whole-image neutrality or positive fragment proof.

The actual Window first defers unready compute pipelines before masking, then
reports successful terminal/restoration. A change from chase_close to chase_far,
one restart, two450tick segments and normal own-window closure are observed
without errors. Full five-view cycling and minimize/resize remain open; the
periodic334replays atcalls360 is not a lifetime count. All failed compile/test,
first-Extract and first-Window experiments are retained, including the observer's
initial merged-order failure. Neither errors nor skipped stages are relabelled
successful draws.

The historical G293 version of launchers/Play GRID BMW Smoke.cmd used a separate baseline
executable and isolated manual profile. The accepted enhanced Motion/Lacetti launchers and executables remain
unchanged. NativeDLAA/HDR, other cars/routes/opponents/damage and dark wheel
rings remain separate work. Private evidence: local/graphics/bmw-boundary-live01/
with source06/build06, dense450-run03, window-cr-run02, window-final-audit01 and
retained failed runs. Executable SHA256:
8f45f35adf3b4e9e8e71e4934080e05268a111d8efe661083b52187bb22ff9e9.

The owner then accepted the manual BMW trial: no remaining critical smoke
problems; minor unnatural appearance is deferred. The complete owner log
manual-bmw-smoke-15099-25937.log (318187bytes,
SHA668c5a2d934d63a84c646cdba53ca481c18a2b4c3813eb7439ac63444051e454)
is retained both at its original path and in
local/graphics/bmw-boundary-live01/owner-session01/, alongside exact launcher,
build/source metadata and camera profile copies plus a SHA manifest. No binary
was copied into that evidence folder. Keep this folder in full. Logs and settings
are a future comparison baseline, not a recorded video or full camera timeline.
No C/R coverage beyond the actual logs is inferred from the owner's feedback.

### G294: reverse native scheduling proof

CPU graph tests now cover the actual native transparency function followed by a
late callback, retaining its typed set, a private Atmosphere-style predecessor and
the real MainPass-to-EarlyPostProcess boundary. A missing native ViewQuery skips
the pipe; the real five-group core then restores exact state and refuses a success
receipt. These are CPU scheduling and failure-path observations, not DLAA images.

The existing early-pass installer delegates to a private shared transaction, so
reverse tests exercise the same mutation checks instead of mirroring them.
Production still installs only the existing early pipe; no late HDR profile or BMW
enhanced admission is enabled. The accepted G293 owner build/log remain unchanged.
The refactor and freshly integrated F571 pass the grid-app crate gate: 443 tests,
strict Clippy and documentation sanity. No native HDR rendering is claimed.
Evidence: ignored local/graphics/native-late-pipe-cpu01/gate02 and source02.json.

### Maintained baseline smoke entrypoint

`launchers/Play GRID BMW Smoke.cmd` now selects the ordinary checkout's
`target/release/grid-app.exe`, rather than an absent ignored trial binary.
It keeps the explicit G293 baseline BMW/Istanbul0 keyboard profile and creates
fresh private data, log and exit-code files per session, after clearing inherited
GRID/WGPU research switches. An optional first argument supplies a quoted game
root. No SDK/DLAA, automatic inputs or existing owner settings are required or
changed. Normal Play GRID launchers/defaults remain unchanged; this does not
admit other cars, Derby, opponents or damage. The maintained command still needs
the integrated artifact's checks and actual runtime evidence; the historical
owner acceptance is not automatically a new-binary or general-profile pass.

### G296: native DLAA late smoke replay (in progress)

The opt-in BMW/Donington native1080 Image profile now executes the same five-group
smoke transaction after native transparency and before EarlyPostProcess/DLAA.
All selected Off/Control/Late arms share strict source-context validation;
Control retains ordinary transparency and is not a neutral late-reorder control.
The new HDR1 path validates current target/depth and actual depth/motion prepass
textures, and retains mandatory restoration/failure reporting. Defaults and the
owner-accepted baseline BMW playable remain unchanged.

Source02 passes450 no-feature tests (before declaration-order cleanup), strict
Clippy in both variants,30 feature smoke tests and a release build. Nine actual
CLI refusals pass. The three native GPU runs exit0 with90PNG+final each and197
ordered-family rows plus request ledgers matching across arms. Late records the
first current HDR1 terminal/restored view at frame3/tick4 and periodic238 replays
in240 calls with errorNone. Request metadata is not a PNG/render-stage join.

The first observer rejected the normal50MiB HDR scene-probe readback after an
otherwise successful Off run. Its failure and files remain intact; a separately
reviewed observer revalidated all original Off files and continued only the two
missing arms. This is an observer correction, with no source/executable change.

Every full RGB pair differs, including Off/Control (max55); residuals remain
unresolved and are not labelled noise. Root's selected partial-cloud0001 window
ROI changes strongly under Late, while the final car remains coherent. The
scenario stops near the pit wall and smoke decays, so this does not establish
heavy-smoke/Window/general/source-compositor parity. A global late layer can
also attenuate a transparent surface geometrically in front of smoke; general
promotion requires foreground/background controls.

Evidence: ignored local/graphics/bmw-native-boundary01, source02/check02,
negative-cli-run01, dense450-run01/resume03-result.json, full RGB/ROI analyses,
and the independent runtime03 audit. Executable SHA256
3a569b745b5f82a1d2d5edd0b90ebfb1ab097d6116dc92d00e98e55677638412.
Selected-route Istanbul and manual Window admission are the next unverified
continuation; the source02 results cannot be attributed to that future code.

The selected-route/manual continuation is applied as source03/source04. It passes
456 baseline app tests, including real Istanbul probe installation/calibration
and the source-sky CPU cube bake. That bake is six 256x256 sRGB faces, not an HDR
GPU validation. Baseline Clippy then rejected four iterator-style expressions
inside the new sky test; source04 changes only those test iterators. The original
failure is retained. Source04/check05 now passes34native smoke tests and three Istanbul tests,
including both actual-resource cases and the existing smoke restart regression.
Both strict Clippy variants and the native release build pass. The new executable
SHA256 is437afa47b978884b6082609b8302c2b8e5882892354b9865e3678ffac5148025.
Fresh Istanbul GPU and actual manual Window/camera/restart checks are pending;
no new playable or broader compatibility is claimed yet.


Current Istanbul RGB controls also retain unresolved residuals: all91 Off/Control
pairs differ, maximum channel24, with36457changed pixels at the largest-count
frame0083. In native0053, the preselected rear-glass rectangle has ordinary
max5 versus Control/Late max94, and the lamp rectangle max1 versus max67. These
are rectangles, not semantic masks; no noise or whole-image neutrality claim.
Exact per-frame counts/histograms/hashes and bundled-tool provenance are saved
under istanbul450-run01/rgb-analysis01/ (result SHAd28cf39555049b0ff6bbd014cdb9706bc2ea0ed91c97c50a51092efadcfaf4f4).

Actual Manual cold Window reaches native prepared1920 and first HDR1 restoration
at frame13/tick0, with errorNone summaries. Automated menu keys were not consumed;
no GoToRace/C/R was recorded. Its predetermined600s harness timeout killed only
the owned child; manual01-result is exit1 and retained. C/R and clean manual exit
are unverified, not a rendering success. One dedicated private EXE/DLL candidate
is preserved with NOT_WINDOW_CR_VALIDATED provenance and no enabled launcher.
Future main integration must use fresh source/build/runtime evidence.

### G297: integrated main with streaming skids

F573-F583 are merged while retaining reflectance0 and explicit skid ownership.
The combined573-source snapshot passes the full1124-test gate, workspace Clippy,
four unchanged physics identities,24quick-soak scenarios,34native smoke tests,
six skid tests, feature Clippy and release. New EXE11c8f0cb44bb4ad9b349f1121d3d9f7f320d16c456553d15c3bb9cc8a119fa90.

A fresh Off/Late Istanbul pair completes0 with90native1080 PNGs+final per arm,
exact197ordered-family rows and90request ledgers. Late first restores HDR1 at
frame3/tick4, with summary240/238/errorNone. Root's actual0053 inspection finds
visible curved tyre strips, glass and lamp ghosts in Off attenuated by Late;
0001/final keep a coherent car. The32eligible wheel-input samples are not a
laid counter; visible pixels supply a separate, limited observation. No old
G296 cube/image proof is substituted. New captures/readbacks and independent
audit are under local/graphics/main-f583-smoke01 and
local/handoff/drafts/main-f583-pair-actual-audit01/.

Manual C/R is still open. An explicit private human-input test uses the same
merged binary and clean unforced Manual arguments, preserving raw log/exit code
without a timeout. It is labelled MANUAL_INPUT_TEST_ONLY; accepted launchers and
the guarded validated-release template remain unchanged. This test's existence
is not evidence that C/R or general playability passed.

## G300 pinned F586 integration smoke control (27 October 2026)

The F584-F586 integration conservatively retains player SourcePart roots outside new car batching while leaving explicitly marked opponents enabled. This protects existing bumper/probe ownership policies; it does not establish that the five-handle native smoke routing was universally broken. An actual ECS mesh test, full1137tests/Clippy/four incoming identities/24quick-soak and native-feature Clippy/build pass. New executable75ccb3ba... has two fresh Istanbul Off/Late controls:197ordered-family rows and90request records match, while raw inter-family order differs and is retained.182native PNGs are preserved, with actual current setup/copy observations rather than an old cube hash.

Root's selected dense0053 view shows glass/lamp/tyre curves attenuating with the car; thin0001/final remain coherent. Actual HDR1 terminal/restoration and five groups are logged; full hashes/step times/independent audit/visual review and cleanup receipts are in G300. This is limited Image proof, not whole-image old/new equality, per-PNG GPU-stage joins, SDK dispatch, a laid-skid counter, real bumper/Manual C/R, every car/damage state or a default/playable promotion. G299's separate scripted damaged-window reset retains its original source/artifact scope. Owner baseline smoke and Motion packages remain unchanged.

## Fresh F590 integration controls (G302, 27 October 2026)

The pinned F587-F590 integration retains the player ownership guard alongside opponent batching/bounds/shadow optimizations. On the new combined dlaa,paint-specular executable, both existing native Istanbul Off/Late cases pass, with197ordered family records and90request-metadata rows equal. Root native inspection again sees selected rear-glass/lens and tyre-curve ghosts attenuate in dense smoke. Early/final partial-cloud views remain coherent; minor dark wheel rings are deferred. This is a fresh-build regression, not a new smoke algorithm or default promotion. Full1137tests/Clippy/four identities/24soak pass. Manual C/R, all damage/cars, per-PNG terminal joins, SDK dispatch and wholeimage neutrality remain unverified. Actual executable, independent audit, visual proof and full private captures are recorded in G302.

G304 fresh F591/F592 regression: native Istanbul Off/Late on the new partial-strip-upload/static-batch executable passes the same two-arm protocol. Root can see actual laid curves in Off0053; Late0053 attenuates them with the glass/lens ghosts through the dense cloud. Early/final partial-cloud views remain coherent, minor wheel rings deferred. This closes that selected new-build regression only, not every queued strip/cold allocator delivery, Manual C/R, allcar/damage, exact image neutrality or default promotion. Full1139tests/Clippy/four identities/24soak and actual receipts are recorded in G304.

## Integrated ordinary BMW entrypoint (G315/G317/G318, 28 October 2026)

The maintained launchers/Play GRID BMW Smoke.cmd uses this checkout target/release/grid-app.exe with fresh private settings/logs and explicit baseline BMW/Istanbul grouped-live flags. The integrated default-feature770ec artifact passes the full1254-test gate, four identities and24quick-soak cases, plus two fresh90-frame Off/Live autopilot controls. Selected dense smoke attenuates glass/lens/skid ghosts; the same artifact also logs a real Window terminal replay and exits0 through the maintained launcher. Full private source/artifact/runtime evidence is in G318. This does not enable the policy for ordinary Derby, all cars/damage or native DLAA; those remain distinct contexts.


## General automatic integration (G329)

Normal rendered driving now uses the shared smoke transaction automatically, without car/track/event/damage/opponent/AA whitelists. It selects the actual main-view colour/depth/MSAA capability, checks the current view and source material pipeline, then replays the existing five groups after transparency. Generic HDR is independent of DLSS and enhanced lighting. Explicit smoke/composition/phase controls, including Off, preserve research comparisons; independent glass material/current-sort controls do not disable the normal fix.

Default544 tests/Clippy, combined-feature552 tests/Clippy and release pass. Four same-artifact Off/Auto pairs cover BMW/Shibuya nativeDLAA with11AI, Derby/STK ordinaryMSAA4 with11AI, Lacetti enhancedSMAA HDR and genuine cracked-glass nativeDLAA. Each has120frames plusfinal and matching selected physical/emission/request controls; Derby additionally compares12public endpoints. Selected dense BMW/Derby images show skid/glass/lamp ghosts attenuated with foreground retained. Real Lacetti glass transitions and deformation occur, but rear-view captures do not establish dense front-crack overlap. Five internal C actions and R also complete with native history resets and healed final damage state. See [G329](../log/G0329.md) and private local/graphics/smoke-automatic01/ for source/artifact/runtime evidence.

These checks support the general normal-path integration, not universal source-compositor parity: foreground transparent overlap, Smashed states, positive smoke after reset, manual UI, device fallback, Android and performance still need their own evidence. Cold/unready frames retain ordinary draws; unexpected masked replay failures restore and report failure rather than silently dropping smoke. No shader, material, texture, particle, physics, lighting or AA settings were changed to hide the defect.


## 8. Particle light (30 October 2026)

Static recovery (Claude Code) for the per-particle lighting port; measurements and the port are in
[SMOKE_RENDER_COST.md](SMOKE_RENDER_COST.md) and [TYRE_SMOKE.md](TYRE_SMOKE.md). Sources: the
pinned analysis PE through `grid_re.py` (master project, decompile cache `00886BD0.c`), capstone
disassembly, and the purchased `shaderpack.pssg` programs disassembled with
`tools/disassemble_packed_grid_shader.py` into private `local/smoke-shaders/`. No live game was
run. [V] verified statically, [D] shipped data, [I] interpretation.

### 8.1 The birth light sample [V]

- Spawn `0x890A10` reads the particle manager's sampler `mgr+0x3880` (`0x890DC0`). When it is set,
  it calls the sampler's virtual +4 with the new particle's world (x, z) and stores the result at
  particle +0x84 (`param_2[0x21]`). The sample is taken **once, at birth**; nothing updates it later.
- The sampler is a sub-object of the particle plugin (static instance `0xDB84E0`, vtable
  `0xCF2B64`) at +0x144, vtable `0xCF2030`. Resource callback `0x737D20` passes its address to
  `0x875AE0`, which stores it in `mgr+0x3880` (the other writers are `0x868D50`, no direct
  callers, and the manager constructor's clear at `0x893F40`).
- `0x738890` resolves two plugins by name: `DebugRendererPlugin` into +0x88 and
  `ShadowMapPlugin` into +0x148, which is the sampler's +4.
- Sampler +4 is `0x740F90`: no ShadowMapPlugin → 1.0; otherwise `0x8F2300(x, z) > 0` → 0.0,
  else 1.0. So the sample is binary: 0 in static shadow, 1 lit.
- `0x8F2300` (ShadowMapPlugin, static instance `0xE3B9A0`, vtable `0xCF2B14`): returns 0 unless
  the plugin is enabled (+0x89) and holds a grid (+0x80) of type 10 (+0x14). Cell indices are
  `trunc((x − origin.x) · inv.x)`, `trunc((z − origin.z) · inv.z)` (grid +0/+4 origin, +8/+C
  inverse cell size), bounded by the grid size +0x10; `0x8F1AC0` walks a 10 × 10 hierarchy and
  returns a signed byte. The same query serves `0x971A20` and `0x97A630` (vegetation renderers).
- The grid comes from a loaded resource node (`0x8F1A70` checks the node type at `0xD032F8`,
  then `0x8F1A20` stores it). It is `route.clm` in every route folder, read by
  `grid_formats::shadow_grid` (the spectators use it already).

### 8.2 The lit vertex stream [V]

Renderer `0x886BD0` fills each vertex stream by element:
- TEXCOORD0 (element `0xF60A20`, `0x88BA7C`): atlas UVs; a second texture-coordinate set gets
  particle +0x84, the birth light sample, on all four corners (`0x88BC9F..0x88BCBB`).
- NORMAL (element `0xF60A14`, `0x88C221`): four constant corner normals (±1, ±1, 1)/√3
  (`0x88C2AB..0x88C38C`, globals `0xE81710..0xE8174C`), multiplied by the billboard rows. The
  in-plane signs match the corner's position signs, so each normal leans out through its corner;
  the third row faces the camera [I: the shaders' depth test shows a −Z-forward view space, whose
  camera third row points back to the viewer]. Interpolated, the normal rounds the sprite like a
  ball.

### 8.3 The shaders [D]

`effects/config.xml` maps `smokeHalf` to `pfx_half_smoke` (lit stream) and
`basicDepthAlphaBlendHalf` to `pfx_unlit_half_depth` (standard stream). In K_Tarmac only
Burnout_circles (Wheel_spin) is `basicDepthAlphaBlendHalf`.

- Vertex programs `pfx_smoke.cg.vp` / `vp_half`: `o1.w = dot(sunDirection, normal)` per vertex
  (sunDirection points towards the light, SOURCE_SKY_LIGHTING.md), TEXCOORD1.x passed through.
- Fragment programs `pfx_smoke.cg.fp` / `fp_half` / `fp_half_edges`, identical light:
  `light = saturate((1 + N·sun) · 0.25 + 0.5) · pfxSunColour · sample + pfxPreMultipliedAmbientColour`,
  `colour = light · texture.rgb · vertex.rgb`, alpha `texture.a · vertex.a · saturate(2.5 · d)`
  with d the scene depth minus the particle's view depth (soft edge over 0.4 m), zero output where
  d ≤ 0. The half variants output premultiplied colour; `fp_half` also writes the edge/alpha MRT.
  The wrap term is affine in N·sun, so per-vertex evaluation and interpolation give the same value
  at every pixel. Light per particle, then, means: sun direction per vertex, sun colour, ambient and
  the birth sample per particle, nothing per pixel.
- `pfx_unlit_depth.cg.fp_half_fakelight` (Burnout_circles): `colour = texture · vertex ·
  pfxUnlitAmbientColour`, same soft depth; no sun.

### 8.4 The light colours [V, D]

The uniform dispatcher submits `pfxSunColour` from lighting +0x130 (`0x743418..0x74345D`),
`pfxPreMultipliedAmbientColour` from +0x140 (`0x743496..0x7434DE`) and `pfxUnlitAmbientColour` from
+0x150 (`0x7434F2..0x743537`), each with w = 1. XML completion parses lighting.xml `pfx_suncolour`,
`pfx_ambient` and `pfx_unlitambient` into those fields (`0x72C134..0x72C1A0`) and packs them with
`0x742B00` (8-bit, about 0.4 % rounding, not reproduced). The constructor defaults all three to
(1, 1, 1) (`0x741386..0x7413AF`). A file with neither `pfx_suncolour` nor `pfx_ambient` gets the
scenery's colours instead: `0x72BAC0` copies backlight sun (+0x1B0) and ambient (+0x1D0) into
them. No shipped track needs that. Shipped values, one per track [D]:

| track | pfx_suncolour | pfx_ambient |
|---|---|---|
| Donington | 0.948 0.911 0.792 | 1.026 1.030 1.064 |
| Istanbul | 0.879 0.786 0.675 | 0.817 0.838 0.873 |
| Le Mans | 0.308 0.322 0.315 | 1.449 1.393 1.346 |
| Nürburgring | 0.246 0.234 0.200 | 1.343 1.348 1.364 |
| Spa | 0.369 0.361 0.282 | 1.114 1.124 1.179 |
| Detroit | 0.754 0.715 0.664 | 1.062 1.088 1.133 |
| Long Beach | 0.278 0.267 0.230 | 1.075 1.097 1.133 |
| Jarama | 0.737 0.737 0.737 | 0.721 0.731 0.744 |
| Milan | 0.251 0.247 0.224 | 1.026 1.026 1.133 |
| Okutama | 0.299 0.283 0.213 | 1.017 1.017 1.017 |
| Shibuya | 0.137 0.156 0.179 | 0.786 0.744 0.682 |
| Yokohama | 0.509 0.509 0.509 | 0.925 0.921 0.910 |
| San Francisco | 0.436 0.395 0.334 | 1.120 1.144 1.200 |
| Washington | 0.483 0.424 0.346 | 1.096 1.096 1.200 |
| Haruna, track file | 1.091 0.949 0.744 | 1.158 1.167 1.200 |
| Haruna, routes 1, 3, 6, 8, 9 | 0.354 0.401 0.413 | 0.321 0.356 0.391 |

The tracks from Jarama on store the file as binary XML. An earlier text here said they omit the
values; DRIG's reader took text only and fell back to (1, 1, 1). `pfx_unlitambient` is 1 1 1, but
0.55 0.55 0.53 in Shibuya, 0.50 in Yokohama and 0.13 0.29 0.42 on Haruna's routes; Jarama and
Washington leave it empty. Le Mans' `daynight.xml` has curves for all three. The ambient term dominates: where the sun
is directly behind a particle it keeps 75-93 % of the brightness it has when the sun is in front.

### 8.5 From the particles to the picture [O, D]

A recorded race of the original in San Francisco (private trace, a frame at the start with eight
half-smoke draws, 1280 × 1024) shows the order and the shader text of every step:

1. The scene depth is reduced to a quarter per axis (320 × 256), nearest and farthest of 4 × 4.
2. Half smoke is drawn into two RGBA8 targets of that size: the colour (display values, ending at
   one) and a mask, one where the particle lies between the block's nearest and farthest depth.
   The light constants are the track file's colours in 8 bits (111/255, 100/255, 85/255).
3. Two passes widen the mask (taps at ±0.5, 1.5, 2.5 and 3.5 texels; the weights sum to 1.72).
4. Two passes blur the colour across and down with 1 6 15 20 15 6 1 / 64. The taps are the mask's
   value in texels apart: smoke is soft at depth edges and unchanged elsewhere. **Not ported.**
5. The result is copied over the RGB10A2 scene (`ONE / SRC_ALPHA`), **before** the meter, the
   adaptation and the final merge. Exposure therefore acts on smoke and scene alike.

### 8.6 Open

- The port has no birth light sample yet; its grid is `route.clm` (8.1).
- The full-size edge redraw (`fp_half_edges`) and its pixel selection; F645 ports the reduced
  pass and the soft fade, not the edge pass (SMOKE_RENDER_COST.md "Reduced smoke buffer").
- Whether 0x730F90's time-of-day path rewrites +0x130..+0x150 for any weather.
