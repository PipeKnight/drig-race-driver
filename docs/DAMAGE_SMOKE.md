# Smoke and steam of damaged parts (row 745)

25 December 2026, Claude Code. A damaged radiator steams, a damaged engine and a wrecked turbo smoke.
Static evidence: `local/compatibility/grid-unpacked.exe` (SHA-256 `aac46a64…4514`) and the shipped data.
Tags: [D] read from the code or data, [V] checked by a run or test, [I] interpretation.

## 1. The original's rules [D]

`effects/vehiclepfxconfig.xml` `<damage>` is parsed by 0x66A020 into the vehicle effects manager
(+C30..+C60), copied per car by 0x66AD40 and applied once per frame by 0x63F080 to **every car**
nearer than the effect distance (`tunePfx.xml` ignoreDist, 400 m), player and opponents alike:

| Part | Function | Level read (0x99A4D0) | Starts above | Particles per second at rest | Node, system |
| --- | --- | --- | --- | --- | --- |
| engine | 0x634DA0 | 3, engine temperature (+CDFC) | 0.99 | 10 | `x0_engine`, `V_Engine` |
| turbo | 0x6355B0 | 1, turbo (+CDF4) | 0.2 | 20, rising to 30 at 0.6 | `x0_exhaust`, `V_Turbo` |
| radiator | 0x635280 | 2, radiator (+CDF8) | 0.2 | 80, falling to 0 at 0.8 | `x0_engine`, `V_Radiator` |

- rate = 10 × effectMultiplier (constant 0xCAFA58), linear between the `min` and `max` damageAmount and
  held outside them; it replaces the emitters' own rate (+138, particles per second, read by 0x89F1B0).
- Then × (1 − |speed| / smokeSpeedMax), clamped to 0..1, with the speed of 0x98DCC0 (car +1648).
  `smokeSpeedMax` is 7 m/s. Only the engine's is read (+C40); it holds for all three parts.
- At or below the first level the system stops; its particles live on.
- For the engine and the radiator every emitter gets the rate, for the turbo only the first.
- The engine has two slots: once the bonnet (part 0xA) is detached the first system stops and
  `bonnet_detached` starts, with its burst. Both name the same node and system in the shipped file.
- A car without the node shows nothing. The nodes are joints of the body's deforming parts
  (`MATRIXPALETTEJOINTNODE` in `cars/*/*_highLOD.pssg`), in the middle of the part [V, all 44 cars].
  `x0_engine` is missing on `ccg`, `imp` and `tra`; `x0_exhaust` under exactly that name exists only on
  `r10` and `sky`. On `390`, `cre`, `gtr`, `lc7` and `ply` the engine's joint lies in the car's origin, so
  their steam comes from under the middle of the car; kept as shipped.

## 2. What a player can see of it [D]

- **Steam** is the visible effect: contacts raise the radiator level, and the car steams when it is slow.
  A radiator above 0.8 gives nothing any more.
- **Engine smoke needs a temperature above 0.99, which a normal race never reaches.** 0x9C4EB0 sets the
  temperature back to its cap (+3A0) every tick, and the cap is at most 0.8 with `standard.hdm`. All
  car setups (`cars/*/*.ned`, `m_damage_file_name`) name `Standard`; `openwheeler.hdm`, whose cap is 1.0,
  is used by none. The write of 1 at a wreck (0xA032C0) and the `blow_engine` event (0x401730) fall back
  to the cap within the same tick or the next.
- **Turbo smoke** needs a wreck: `standard.hdm` gives the turbo no collision damage, and 0xA032EC sets
  its level to 1 only on a car with a turbo (+104D). With the node that leaves `r10` and `sky`.

## 3. Port

- `grid_tools::damage_smoke`: `Config` (the file), `Levels` (the car's words), `Source::rate` (the rules).
  It only reads the damage model. That model raises the turbo level at a wreck on every car
  (`deformation_publication`), so `Levels::vehicle` tests +104D itself.
- `grid-app/src/damage_smoke.rs` follows every car, live and in replays, and starts, steers and stops its
  systems in `effect_systems.rs`, the particle player shared with the sparks of contacts
  (GROUND_EFFECTS_RESEARCH.md section 7). A replay records the engine level of every car
  (`DamageEffects::engine`) and the radiator level in 63rds in the flag bits.
- `smokeHalf` emitters (all of `V_Engine`, `Smoke_Main` of `V_Radiator`) are drawn as guests of the tyre smoke:
  the reduced buffer limits their light to white, blends on display values and fades them within 0.4 m of a surface.
  The steam's texture `Smoke08` has a group of its own there (`tyre_smoke::GUEST_TEXTURES`, F1870). With a mesh of its
  own, as at first, the steam had a glaring core. `Cover` (additive) and
  `V_Turbo`'s two (`basicDepthAlphaBlendHalf`, `litDepth`) have a mesh each; the turbo's still blend in linear
  light (row 678).
- Compared with the original (Supra standing, Washington and Shibuya, radiator level 0.35 and engine level 1, cockpit
  and chase view): by day a faint low haze from the cockpit, next to nothing above
  the roof. At night in Shibuya, about 100 m
  after the grid, the steam's brightest spot from the cockpit is 208 of 255 (original 187 to 193, white is 236). On
  the dark grid itself it is brighter, because the exposure follows the view. Engine smoke practically invisible.
- The systems last, so they do not count against the player's limit of 80: at most three per car. Without
  damage the frame costs a check of the levels.
- `GRID_DAMAGE_SMOKE=CAR,ENGINE,RADIATOR,TURBO[;…]` (developer builds) shows the given levels instead of
  the cars' own, for pictures. The damage itself stays as it is.
- A system's own offset (`relPosition`, 0.4 m forward for the steam) turns with the car: 0x898C9A adds it
  to the system's place, and the node's matrix is applied to the sum (TYRE_SMOKE_RESEARCH.md 4.1).
- `V_Engine` ends its births after 0.5 s in the file; the port lets it go on while the level holds [I: the
  original's rate update implies a held system; with the shipped data it is never seen].
