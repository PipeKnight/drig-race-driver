# Original AI mistakes, failures, drafting and race pacing — research (F-AI-04)

15 October 2026, Claude Code. Static analysis of the hash-identified private analysis PE
`local/compatibility/grid-unpacked.exe` (SHA-256 `aac46a64…4f34514`, base 0x400000).
It continues [AI_DRIVER_RESEARCH.md](AI_DRIVER_RESEARCH.md),
[AI_OVERTAKING_RESEARCH.md](AI_OVERTAKING_RESEARCH.md),
[AI_AVOID_RECOVERY_RESEARCH.md](AI_AVOID_RECOVERY_RESEARCH.md) and
[AI_DRIVER_PORT.md](AI_DRIVER_PORT.md).

- The running original game (PID 7208) was **not** touched. The only live values quoted
  are re-decoded from the read-only driver dumps taken earlier for F290
  (`local/ai-research/live/driver00..11.bin`, `drivercfg.bin`).
- No game file, Steam install or Ghidra project was modified. Ghidra 12.1.4 ran headless
  with `-readOnly -noanalysis` on an idle project copy (`local/driving-assists/ghidra-project`)
  because the shared `local/phase3` project was locked by another session.
- Decompiler output, disassembly listings and helper scripts are private under ignored
  `local/ai-mistakes/` (and the earlier attempt's `local/ai-choreographer/`).
- This document holds only addresses, offsets, constants, shipped parameter values and
  structural descriptions.

Labels: **[V]** verified in disassembly/decompilation; **[D]** shipped data;
**[I]** interpretation, not verified. Notation as in the avoid/recovery document:

- `cfg+X` is the shared driver config; the getter 0x7A3840(i) returns `cfg+0x18+0x14·i`.
- `vcfg+X` is the vehicle config.
- `map[k]` is the driver's mapped value; the index table is at 0xE4CE20 (12-byte records).
- `req+X` is the request at driver+0x2CE0.
- `own+X` is the AI car state.
- `drv+X` is the AI driver object (stride 0x4FE0).

## 0. Answers

1. **Mistakes.**
   - There are two mistake sources. Both feed one per-driver mistake slot at drv+0x3100
     (§2):
     - A **random brake-line generator** (0x787620) driven by `mistake_probability` and the
       `mistake_brake_*` mappings. It is **switched off in every shipped mode**:
       `generateMistakes` (cfg+0xCAC) is built-in false and absent from the XML, confirmed
       false in the live config dump [V+D].
     - The **choreographer** (`ai_choreographer.xml`, game code 0x401000–0x40C000) [V].
       - It schedules scripted events relative to the human player's race distance. It
         picks an AI car 0–250 m **ahead of the player** (so the player sees it), weighted
         by `1 − Mistakes` characteristic.
       - Event types: `mistake` (`brake_lock`, `brake_spin`, `powerout_spin`), `blow_tyre`
         and `blow_engine`.
   - Mistake types (enum 0xCF6F64) [V]:

     | Value | Name |
     |---|---|
     | 0 | brake_heavy |
     | 1 | brake_light |
     | 2 | brake_late |
     | 3 | brake_early |
     | 4 | brake_spin |
     | 5 | powerout_spin |
     | 6 | brake_lock |

     Effects [V]:
     - brake-line trigger distance scaled (early/late);
     - brake pedal floor/cap (heavy/light);
     - rear grip cut on braking with excess speed (brake_spin, rear grip 0.2 for 3 s);
     - forced full throttle plus rear grip 0.4 on corner exit (powerout_spin, 3 s);
     - one wheel's grip 0.2 under braking (brake_lock, until the next brake line or 5 s).
   - **Failure bytes**: lost_control's four bytes are the car adapter's `+0x254` (vtable
     0xCAFC54 slot +0x18 = 0x40B4F0), filled through the virtual setter 0x40B640 (slot
     +0x34).
     - The `blow_tyre` event sets a random wheel's failure flag `wheel+0x7C = 1` (vehicle
       `+0x1990 + w·0x150`) [V].
     - That this flag is what reaches `+0x254` is [I]: the virtual caller of the setter was
       not found.
     - `blow_engine` raises engine/radiator damage and, 2 s later, sets drv+0x316D. That flag
       gates the damage-based `retire`/`race_damaged` tests [V].
2. **Drafting** is an aerodynamic effect of the car manager, not of the AI.
   - Correction (L30, 2026-12-09): the car manager's inter-car factor `0x9B2330` writes every
     car's air density (+0x21C4) every frame before the vehicle jobs. The aero stage
     multiplies drag by it. A car within the leader's speed in metres behind it, and nearly in
     line, drops to 0.5 density; the leader gains a third as much. Ported as
     `grid_world::slipstream` (details in its module comment). The earlier displacement scan
     missed the write because it goes through the manager's car pointer array [V decompiled].
     The drag coefficient (+0xE10) is still written only at construction.
   - The AI `draft` behaviour (score 4) moves the desired lateral offset onto the car ahead
     at dfOffsetMergeFactor, with **no speed, throttle or grip bonus** [V].
   - Its test is **disabled in every shipped mode** (`test_draft false`) [D].
   - `slipStreamTime` is only a team-radio speech variable [V registration].
3. **Catch-up / rubber-banding** [V] acts on **engine torque** and **tyre grip**, and on
   corner speeds for a few cars. Per AI car per tick:
   - **Power**: engine `+0xE8` torque factor (vehicle +0x1888) = clamp(catch-up power ×
     choreographer power factor, 0.1, 2.0) (0x5C5B50 → 0x98F2D0 → read by engine torque
     0x9B1B90).
     - **Catch-up** (`catchup.xml`, 0x90CCE0): cars **ahead of the player** by more than
       minDistance lose power linearly down to powerAtMaxDistance (0.4–0.6). maxDistance can
       be extended to the leader's gap.
     - Cars **behind the player** by more than 50 m gain up to 1.2× at 400 m.
   - **Grip**: each wheel's grip scale (`wheel+0x80`) = request grip multiplier × manager
     grip factor (0x408710). The manager factor is:
     - `race_start_factor_2` 1.25 for the first 750 m of race distance;
     - afterwards `1 + off-line assist`: up to +0.25 inside / +0.5 outside when 4 m off the
       racing line in a corner.
   - **Corner speed**: `S = max(A · corner_speed_in_ratio, B)` with A = drv+0x3154 and
     B = drv+0x3158.
     - A is the **conveyor belt** multiplier: 1.1 while one designated car is pushed
       forward, 0.7 while it drops back.
     - B = 1 for AI cars ahead of the player in the first 100 m and for faster classes.
   - Leader/last-place logic exists only as:
     - the conveyor's target places (2–3 forward, last two backward);
     - `useLeadForMaxDistance`;
     - the choreographer's per-position chances.
   - Characteristics:
     - **Speed_In** drives corner_speed_in_ratio and corner_brake_distance_factor (ported).
     - **Speed_Out** has no effect: `corner_speed_out_ratio` has no reader [V], and the lift
       angles are constant in the data [D].
     - **Virtual_Performance** contributes 1 % (`0.01·VP + 0.99·x`) to a per-car value in
       the vehicle manager whose consumer was not traced [V/I]. It is not an AI pacing input.
4. **Remaining behaviours**: race_damaged (9), controlled_stop (20), block (7, test off),
   draft (4, test off), visibility_loss (6, **on**), lost_control (21), damage retire (10)
   and let-pass (part of race, not a behaviour). Table and sizes in §5.

## 1. Corrections to earlier documents

- **AI_DRIVER_RESEARCH §4.1** "ctx+0x38 (A,B) unresolved; candidate rubber band" [V]:
  - ctx+0x38 is drv+0x3150 (argument 11 of 0x79CAA0 from 0x79EE30).
  - A = drv+0x3154 (init 1.0) is written only by the conveyor belt (0x403E20).
  - B = drv+0x3158 (init 0) is written by the race-start/class rule (0x404C90) and reset
    every manager tick (0x404B50).
  - catch-up does **not** touch A/B; it changes engine torque.
- **AI_DRIVER_RESEARCH §4.2 / §7** "× mistake_brake_early/late factor during a
  choreographed mistake": the early/late factor applies while the **pending** mistake is
  early/late. Only the (disabled) random generator produces those types; choreographed
  events use only types 4–6. Heavy/light apply while **active** (§2.5).
- **AI_DRIVER_RESEARCH §7** catch-up "consumer not found": found, §4.1.
- **AI_AVOID_RECOVERY §3.6 / §4.4**: the lost_control failure bytes are car-adapter
  +0x254 (§2.8). They are not computed by the AI.
- **Record/own state +0x14C** (AI_OVERTAKING §5.1 "state 2 = moving toward us [I]") [V]:
  - 0x406F50 sets own+0x14C from the participant's status (`+0x6C`): 0 → 0, 4 → 2,
    anything else → 1.
  - F302 observed the player record 0 and racing AI cars 1 live.
  - So state 2 is "participant status 4", not a motion state. Status `+0x6C` is the
    controller type set by the grid builder 0x603420: 0 for a controller of kind 2 (local
    human), 3 for a flagged slot, 1 otherwise; **4 for the extra "car %u" entries it adds when
    the touge state `[race+0x23EC]+8 == 1` (midnight_touge, TOUGE.md)** [V]. The HUD skips
    status 4 on the minimap (0x6BA460) and blanks its name tag (0x6138D0) [V]. So state 2 is
    midnight-touge traffic [I, strong]; it never occurs in a circuit race. A second 0x603420
    branch also writes 4 under a per-slot flag table (mode not identified).
  - Writers of the state: ctor 0x775EC0 and reset 0x776010 set 3 (not yet classified);
    0x406F50 (via 0x408540 all participants / 0x408580 one) maps the status; 0x40B7A0
    copies it; 0x777A20 (record ctor, 3), 0x777A80 and 0x77F970 copy it into record +0xFC [V].
  - Readers of record +0xFC (complete scan of 0x770000–0x7B0000) [V]: `== 0` in 0x77B7D0
    yield, 0x789700 follow setup, 0x78F6F0 pass check (ported F1273), 0x78B560 scan
    front/rear point, 0x77E3B0 retire-stuck player test; `== 2` in 0x79A530 avoid racing
    exclusion and 0x77DB90 attempt_overtake oncoming rule. The last four are not yet ported
    faithfully (AI_OVERTAKING §5.1); the port's motion-derived `Other::backwards()` stands in
    at three of them.
  - The overtaking side checks that require state 0 apply to the player's car only; the port
    follows this since F1273 (open question 1, answered).
- **Mapping index order**: the 0xE4CE20 records are `(name, index, 0)`; indices 11–16 are
  corner_speed_in_ratio, corner_speed_out_ratio, corner_brake_distance_factor,
  throttle_corner_lift_start/end_angle and throttle_confidence (not the XML order). The
  mistake mappings are 33–39 (§2.3) [V].

## 2. Mistakes

### 2.1 Mistake slot drv+0x3100 [V]

Built in the driver constructor (0x79EB34..) and reset at 0x79EFD2.

| Offset | Meaning |
|---|---|
| +0x00 | pointer to the per-driver RNG at drv+8 |
| +0x04 | spin duration (3 s, .rdata 0xCB1790) |
| +0x08 | other duration (5 s, 0xCB093C) |
| +0x0C | probability (`map[33]`, set by 0x7758A0) |
| +0x10..+0x28 | 7 cumulative weights |
| +0x2C/+0x30 | **pending** type object / value (−1 = none) |
| +0x34/+0x38 | **active** type object / value |
| +0x3C | pending timeout |
| +0x40 | active timer |
| +0x44 | last brake-line id |
| +0x48 | brake-line counter |
| +0x4C | locked wheel index |

Small methods:

| Address | Method |
|---|---|
| 0x7758A0 | init (probability in [0,1]; weights each in [0,1], else error 0x16) |
| 0x7759E0 | set probability |
| 0x7759F0 / 0x775A20 | enum value ↔ name |
| 0x779990 | **SetPending(type, timeout)** |
| 0x7799B0 | **Activate** |

0x787620 (the per-tick update) is called from 0x79EE30 **after** arbitration and the behaviour
drive and **before** the controls (drv+0x9F8 vfunc +8 → 0x794310).

### 2.2 Weights and probability (0x779800, end of the mapping updater 0x793310) [V]

- probability = `map[33]` mistake_probability (holder drv+0x3094; 1.0 if absent);
- weights `w[k]` for type k = mapped `[heavy 36, light 37, late 35, early 34, brake_spin
  38, powerout_spin 39, brake_lock 49]`.
  - Index 49 is past the 48-entry table; the live holder there reads 0.0, so brake_lock is
    never drawn randomly. Default when a holder is null: 1/7.
- Live (Normal, d = 0.606) [V live]:
  - driver 0 = `p 0.1015, w [0.600, 0.956, 0.441, 0.120, 1.0, 1.0, 0.0]`;
  - the other drivers p 0.113–0.158, matching the bilinear mappings with their Control /
    Mistakes characteristics [D].
- Mapping limits [D] (difficulty 0/1 × characteristic 0/1; `value` is unused when limits
  exist):

  | Mapping | Characteristic | Limits |
  |---|---|---|
  | mistake_probability | Mistakes | 0.2 / 0.15 / 0.13 / 0.07 |
  | early | Control | 0.1 / 0.15 / 0.2 / 0.1 |
  | late | Control | 0.4 / 0.35 / 0.5 / 0.5 |
  | heavy | Control | 0.75 / 0.6 / 0.7 / 0.6 |
  | light | Control | 0.85 / 0.92 / 0.96 / 0.98 |
  | brake_spin / powerout_spin | Control | 1.0 |

### 2.3 Random brake-line generator 0x787620 (inactive in shipped data) [V]

On a change of the request's brake-line id (`*param3`, from the brake-line object at
drv+0x2E44 +4):

1. +0x44 = id. An **active** mistake of type 0, 1, 2, 3 or 6 is cleared. Spins (4, 5)
   survive.
2. Draw a mistake only if **all** of these hold:
   - `req+0xB4` (set each tick by 0x7978D0 = `generateMistakes` unless race_finished fired);
   - no pending mistake;
   - `++counter > mkNumBrakeLinesBeforeMistakes` (cfg+0xC84 = 3);
   - `rand01 ≤ p`;
   - id ≠ −1.
3. Then `r = rand01`; pending = the type with the **smallest weight strictly greater than
   r** (ties keep the lower index), with pending timeout 60 s (0xCAFEC4).
   - With the live weights: r < 0.12 → early; < 0.44 → late; < 0.60 → heavy;
     < 0.956 → light; otherwise brake_spin.

Every tick:
- Pending timeout −= dt and active timer −= dt. Expiry clears the slot.
- Then the grip override:
  - active 4: `req+0xB8/+0xBC` (rear wheels RL/RR) = mistakeEntrySpinRearGrip (vcfg+0x388,
    0.2) and the fronts = 1.0;
  - active 5: rears = mistakePowerSpinRearGrip (vcfg+0x360, 0.4);
  - active 6: all four wheels = 1.0 except wheel `+0x4C` = mistakeBrakeLockGrip (vcfg+0x374,
    0.2). Slot order is +0xC0 FL, +0xC4 FR, +0xB8 RL, +0xBC RR.
- This overrides the racingGripMultiplier that 0x7978D0 wrote, and any lost_control grips.

`generateMistakes` = false: no XML section sets it, the constructor default is false, and
live `drivercfg.bin` byte +0xCAC = 0. The live `req+0xB4` is 0 on all 12 drivers [V+D].

### 2.4 Activation 0x7799B0 and its four call sites [V]

`Activate`: if pending ∈ 0..6 and no active mistake:
- active = pending, pending = −1, timer = 5 s;
- spins (4, 5): timer = 3 s;
- brake_lock (6): wheel = RNG int in [0, 4).

| Site | Condition (pending type) |
|---|---|
| 0x7888AB brake-line trigger 0x7886C0 | 2 or 3 when the trigger distance is reached |
| 0x7889C7 same, while braking | 0, 1 or 6 once the brake-line brake is > ~0 |
| 0x77A152 handbrake byte 0x77A110 | 4 if brake-line braking is active this tick (brake-line object +0x16: cleared at 0x7929DD before every brake, set at 0x7889B0 when the line asks for any brake, so full brake +0xB2 leaves it clear) and `speed − line target ∈ (8, 12) m/s` (.data 0xE4D0C0/0xE4D0BC) |
| 0x77A491 throttle limiter 0x77A450 | 5 if the governor's "past the brake line / in corner" flag (brake-line object +0x15, set while the held line target applies, cleared when no line and not cornering) is set, the previous throttle > 0.6 (0xE4D0C8) and speed > 10 m/s (0xE4D0C4) |

### 2.5 Effects [V]

- **Brake-line trigger** (0x7886C0): trigger distance × mistake_brake_early_factor while
  **pending** = 3, × mistake_brake_late_factor while pending = 2. Both shipped factors are
  < 1 (Normal, control 1: early 0.12, late 0.44), so **both make the braking point later**
  [D]. Port the data, not the names.
- **Brake output**: while **active** = 0, brake = max(brake, heavy factor) (0.6); while
  active = 1, brake = min(brake, light factor) (0.956).
- **powerout_spin**: 0x77A450 returns 1.0 while active = 5. 0x783180 takes the **max** with
  the min-of-limiters, so the throttle is full regardless of traction control and corner
  lift (unless braking). Rear grip 0.4 for 3 s.
- **brake_spin**: rear grip 0.2 for 3 s (no pedal change).
- **brake_lock**: one wheel's grip 0.2 until the next brake line or 5 s.
- **Cancellation**: 0x794310 clears the active mistake when speed < 10 m/s (0xCAFA58).
- Consequences are ordinary physics plus the existing tests. A spin trips `spun` →
  recovery (11+), or lost_control spin mode (21) when the yaw rate is > coSpinSpeed.

### 2.6 Choreographer (`ai_choreographer.xml`) [V structure, D values]

The manager (game object; tick at 0x4093E0..) runs, in this order:
1. reset 0x404B50;
2. conveyor slots 0x4041A0 → 0x403E20;
3. touge traffic;
4. triggers 0x408E50 [I name];
5. 0x4047E0;
6. 0x404860;
7. race-start/assist 0x404C90.

**Gates of the tick 0x4093B0** [V static, O live, F1381]: only
the enable byte +0xBDD and a race-clock check through the timer object at +0xBD8 (the manager
does not run before the go). There is no check of the reference car's status. In the capture of
2026-12-12 (docs/AI_LIVE_ROWS_2026_12.md §3) the conveyor and the lapping yield kept running
for 450 s after the parked player retired.

**Which set a race takes** [V static, F1923]. The race set-up 0x4077E0 calls 0x404F40, which
stores a name at manager +0x9F4; the loader 0x409A60 takes the set with that `discipline`, else
the one named `default`. In this order:
1. the race mode: 1 `network`, 2 `garage`, 3 `special`, 4 `test_drive`, 6 `first_race`;
2. `le_mans` when the race is the time-limited 24 Hours (race vfunc +0x98; not `le_mans_series`);
3. the event's format by name (0x62B490, table 0xDB39CC): `single_demolition_race`,
   `drift_battle`, `drift_grand_prix`, `drift_freestyle`, `pro_touge`, `midnight_touge`;
4. for a `single_race`, `city` or `circuit` by the track, which share one set.

| Set | Conveyor | Scripted mistakes and failures | Race-start factors | Lapping yield | Takes far wrecks away |
|---|---|---|---|---|---|
| `circuit`, `city`, `default` | from 6 cars, 1.1 for places 2-3, 0.7 for 0-1 | by distance | yes | yes | yes |
| `first_race` | no | three staged ones | yes | no | yes |
| `le_mans` | no | by race time | yes | yes | yes |
| `single_demolition_race` | from 10 cars, 1.1 for places 2-8, 0.5 for 0-1 | by distance, more likely | yes | no | no |
| `drift_battle` | no | no | no | no | yes |
| `pro_touge`, `drift_grand_prix`, `drift_freestyle` | no | no | no | no | no |
| `midnight_touge` | no | no (has the traffic) | no | no | no |
| `network`, `garage`, `test_drive`, `special` | manager off | | | | |

The port picks the name with `ai_pacing::rules_name` in the app and the race tools. Until
F1923 the app gave every race but a Drift Battle the `circuit` set.

**Reference car**: the participant with flag +0x28 (the human player, 0x405890). **Race
distance** = laps-completed fraction × lap length (0x4022A0: participant progress vfunc
+0x48 × `+0x80→+0x70`) [V: progress-track metres from the finish gate]. With
`use_time_limit` it is race time (0x402CD0), and the windows are spread over the race's time
limit instead of its distance, without `max_distance` (0x402B50) [V static]. Only `le_mans` uses
it; the port does so since F1923.

Verification (F1249, Yokohama Docks drift captures of 2026-12-09):
- Each AI car's catch-up factor leaves 1 where the car is 488–498 m of progress-track
  distance past the finish gate. On route_7, gate 0 is the finish and the flips are at
  488–497 m. On route_0, the finish split is gate 56 (2455.0 m in file order), and the flips
  at 424–425 m in file order are 497–498 m past it.
- `min_race_distance` is 500. The few metres short of 500 are the capture's sample spacing
  and the projection of the car's position onto the gates.
- The AI line is about 190 m shorter than the progress track (2337 m against 2527 m on both
  routes). A line-arc distance therefore starts catch-up 40–100 m late; the port's
  line-measured runs flipped at 537 m (route_0) and 596–603 m (route_7).
- With the progress metric the port flips at 497–500 m past the finish gate on route_0
  (424–427 m in file order) and at 492.5–496.1 m on route_7, against 488–498 m in the original.

**Candidate list** (0x405890, per trigger):
- every non-human participant whose status ≠ 4;
- class filter unless `affect_higher_classes`;
- base weight `b = clamp(1 − Mistakes, 0, 1)` (characteristic name at 0xCAF2A0), initial
  weight `0.5·b`.

**Trigger fields** (0x4067A0):

| Offset | Field (default) |
|---|---|
| +0x1DC | priority |
| +0x1E0 | min_distance |
| +0x1E4 | max_distance |
| +0x1E8 | min_race_distance |
| +0x1EC | min_event_separation |
| +0x1F0 | min_time |
| +0x1F4 | min_distance_ahead (1) |
| +0x1F8 | max_distance_ahead (100) |
| +0x1FC | select_closest |
| +0x200 | max_events (1) |
| +0x204 | chance (1) |
| +0x208 | affect_higher_classes |
| +0x209 | use_time_limit |

It also holds a `position` list (index, chance, rolled flag) and an `event` list.

**Arming** (0x4059F0, every tick while `max_events == 0` or the slot counter < max_events):
- `min_time` timer −= dt, and `last fire distance + min_event_separation − now` is
  recomputed. When both are < 0:
  - each candidate: `eligible = rand01 < weight·chance`, then
    `weight = clamp(weight + 0.1·b, 0, b)` (0x402AD0, 0.1 = 0xCAFCD4);
  - each `position` entry: `allowed = rand01 < chance`;
  - schedule the next window (0x402B50):
    - `start = max(min_race_distance·L, min_distance)`;
    - `end = L` or `max_distance` if 0 < it < L;
    - `slot = max((end − start)/max_events, min_event_separation)`;
    - window k (k = slot counter, then ++) = `[start + k·slot, start + (k+1)·slot]`,
      clamped to `end`;
  - pick the event uniformly from the trigger's list (0x778610 inclusive range).

**Selection** (0x406CF0, every tick):
- Once the reference distance is past the window start (re-arm if past its end), take the
  first eligible candidate, or the closest if `select_closest`. A candidate must have:
  - a position entry that is not disallowed (the entry index is matched against the
    participant's position vfunc +8 [I: race place]);
  - a track distance ahead of the reference in `(min_distance_ahead, max_distance_ahead)`
    (0x90BEA0, same route only).
- **Fire** (0x406EE0): event count++, the car's weight ×0.5, min_time timer reset, last
  fire distance = now.
- The event starts only if `speed ≥ event min_speed` (0x401630).

**Events** (vtables 0xCB0108 blow_engine, 0xCB0124 blow_tyre, 0xCB0140 mistake):
- **mistake** (parse 0x404360: `+0x7C` type by name, `+0x80` timeout 60):
  - start 0x4018A0 → drv+0x3100 SetPending(type, timeout);
  - update 0x401920: running while active == type;
  - stop 0x4018D0 clears pending.
  - The `tyre_smoke` flag sets participant `+4→+0x64` while running (0x401690).
- **blow_tyre** (0x404200): random wheel w ∈ [0, 3]:
  - vehicle `wheel+0x7C = 1`;
  - damage-state update 0x9EF020/0x9DE440/0x98A100 with wheel w flagged;
  - done after 2 s (0xCB8DA4).
- **blow_engine** (0x401730):
  - damage component 3 (engine, also own+0x11C via 0x401080) = max(current,
    engine_damage);
  - component 2 (radiator) = max(current, radiator_damage) (0x99A4D0/0x99A4E0);
  - after 2 s **drv+0x316D = 1** (§2.8).

Shipped `circuit` triggers [D] (chance is per-car per arming; `ahead` is metres ahead of the
player):

| Trigger | Events | min_distance / sep / min_time | max_events | chance | ahead | positions |
|---|---|---|---|---|---|---|
| mechanical_failures | blow_tyre_fast (≥ 60 m/s), blow_engine_slight (radiator 1, engine 0.25), blow_engine_total (1, 1) | 5000 m, from 25 % of the race / 5000 m / 120 s | 3 | 0.15 | 20–150 | index 1: 0.5 |
| major_errors | powerout_spin, brake_spin (≥ 30 m/s, timeout 60) | 500 m / 500 m / 20 s | 40 | 0.3 | 5–250 | index 0: 0.33, index 1: 0.66 |
| minor_errors | brake_lock (≥ 30 m/s) | 400 m / 200 m / 5 s | 100 | 0.75 | 0–200 | – |

Example: a 3-lap Donington race, L ≈ 12,012 m [I L]. Windows are 5000 m (failures, at most
two windows fit), 500 m (major) and 200 m (minor) of player race distance.

### 2.7 Worked consequence [I]

- A mistake needs a car **within the ahead range in front of the player** when the window
  opens. A player far behind or far ahead of the pack sees few events.
- With `1 − Mistakes` weights, the cars with Mistakes 0 are picked most.
- Without a human car (headless AI-only runs) there is no reference and no events.

### 2.8 Failure bytes and the damage chain [V unless marked]

- lost_control test 0x77ED50 reads the four bytes returned by `own` vfunc +0x18. The car
  adapter (vtable 0xCAFC54, built over the participant) implements +0x18 as `lea eax,
  [ecx+0x254]` (0x40B4F0).
  - The bytes are written only by the virtual setter 0x40B640 (slot +0x34, `n ≤ 4`) and
    cleared at 0x40B48F/0x40BFB4.
  - The setter's caller was not found in 0x401000–0x40C000 or 0x5B0000–0x5D0000.
  - Linking blow_tyre's `wheel+0x7C` to these bytes is therefore **[I]**, strongly
    suggested by the per-wheel layout and by retire counting failures.
- Then (AI_AVOID_RECOVERY §4.4): lost_control fires at speed > rtRetirementSpeed + 5
  (20 m/s).
  - Above crashMinSpeed (50) it runs the crash mode (crash PID, crashRearGrip 0.1, spin/flip
    angles, `req+0xD0` flip).
  - Otherwise it cuts the failed wheel's grip to 0.1 and wobbles at rtRetirementSpeed.
  - Retire (10) then drives to a retire point.
- 0x408710 also writes the vehicle inertia factor (+0x21C0) = crashInertiaFactor (vcfg+0x61C,
  0.1) while `req+0xD0` is set, else 1.0.
- **Damage gate**: retire test +0xD (damage > damage_retirement_ratio) and +0xE
  (damage ≥ 0.5 → race_damaged) are evaluated only when test context +0x34 → +0x1D, i.e.
  **drv+0x316D**, is set. Only `blow_engine` sets it.
  - own+0x11C damage = engine damage component (0x401080).
  - Contact damage alone therefore never sends the AI into race_damaged/retire [V].

### 2.9 Failures closed: failure bytes, lost_control modes and blow_engine (row 37) [V unless marked]

This answers §8 Q2. §8 itself is left unchanged.

**Failure bytes = the vehicle's deflated flags.**
- The AI car-state update 0x402D20 loops over the four wheels and calls 0x9910A0, which
  returns `wheel+0x7C`. The wheel is at `car+0x1990+w·0x150`, in the order RL, RR, FL, FR.
- It then calls adapter slot +0x34 = 0x40B640 (at 0x403701), which copies the four bytes to
  adapter +0x254.
  - Adapter vtable 0xCAFC54 slots: +0x28 0x40B580, +0x2C 0x40B5C0, +0x30 0x40B610,
    +0x34 0x40B640, +0x38 0x776010.
- blow_tyre 0x404200 picks w = RNG 0..3 (0x778610) and sets `wheel+0x7C = 1`. It then applies
  the damage state with flag[w] = 1 (0x9EF020 → 0x9DE440) and is done after 2 s.
- 0x9DE440 (damage-state apply):
  - queues event type 2 per newly set flag at car+0x21DC (count +0x21EC, at most 4);
  - copies the state to car+0x22D0;
  - sets, per wheel, `wheel+0xE0` (current radius) = `wheel+0xF8` (deflated radius) if
    `car+0x22E0+w` is set, else `wheel+0xF4` (normal radius);
  - sets car+4 = 1 and publishes the deformation through 0x9BB1E0.
- In the vehicle code (scan 0x970000–0xA40000), only 0x9910A0 reads `wheel+0x7C`.
  - So the flag itself causes no grip loss. The car's "failed wheel parameter" is the
    deflated (rim) radius.
  - 0x98A100 is empty. 0x996BE0 (reset wheel history) clears the flags and sets the AI grip
    scales back to 1.0.

**lost_control.**
- Test 0x77ED50 (type 19):
  - +0xC = own speed (own+0xD0);
  - +0x10 = rtRetirementSpeed (cfg+0x478) + 5.0 (.rdata 0xCB093C);
  - it fires when any failure byte is 1.
- Score 0x78B180:
  - the lost_control score when that test fired and speed > its threshold;
  - otherwise when the spun test (type 1, 0x77E5B0) fired and its +0xC is set. Spun +0xC is
    `|dot(angvel own+0xC0, up own+0x40)| > coSpinSpeed` (cfg+0xB94, 1.6 rad/s;
    AI_AVOID_RECOVERY §3.1). This is the "spun and fast" branch, and its threshold is known.
- Activation 0x776AB0 sets the grip slots. The first failure byte that is set gets 0.1
  (.rdata 0xCAFCD4) and the rest get 1.0 (0xCAF888):
  - byte 0 (RL) → +0x6C;
  - byte 1 (RR) → +0x70;
  - byte 2 (FL) → +0x64;
  - byte 3 (FR) → +0x68.
  - So the slot order is +0x64 FL, +0x68 FR, +0x6C RL, +0x70 RR.
  - The 0.1 applies only while lost_control runs. Below rtRetirementSpeed + 5 the score
    drops, and retire (10) drives with normal grips on the deflated radius: the car limps
    and does not spin.

**Crash mode 0x77D200** (speed ≥ crashMinSpeed).

The vcfg fields follow the string order, stride 0x14; live values are from
`local/ai-research/live/vehcfg-decoded.tsv`.

| vcfg | Name | Live |
|---|---|---|
| 0x518 / 0x52C / 0x540 | crashPidKp / Ki / Kd | −2 / 0 / 5 |
| 0x554 / 0x568 / 0x57C / 0x590 | crashPidLp / Li / Ld / Lo (limits) | 5 / 5 / 5 / 10 |
| 0x5A4 / 0x5B8 | crashFrontGrip / crashRearGrip | 1 / 0.1 |
| 0x5CC / 0x5E0 | crashSpinAngle / crashFlipAngle (degrees) | 80 / 30 |
| 0x5F4 / 0x608 | crashFlipTimeout (s) / crashMaxRollSpeed | 4 / 4 |
| 0x61C | crashInertiaFactor | 0.1 |
| 0x630 | crashMinSpeed (m/s) | 50 |

Each tick:
- `req+0x84` (desired speed) = 0.
- While not spun (mode +0x77 = 0):
  - full brake `req+0xB2 = 1`;
  - the steering PID gets Kp, Ki, Kd at +0x18/+0x1C/+0x20 and the limits at +0x24..+0x30.
    The gains hold for one tick: 0x7978D0 restores the normal ones (cfg+0x220..+0x298)
    before every drive;
  - grips: fronts (+0x64/+0x68) = crashFrontGrip, rears (+0x6C/+0x70) = crashRearGrip;
  - when |slip angle own+0xD4| > crashSpinAngle·π/180, set +0x77 = 1. Brake, gains and grips
    are then no longer written.
- Flip, while not finished (+0x76 = 0), once |slip| > crashFlipAngle° or the flip timer
  +0x84 > 0:
  - if timer < crashFlipTimeout and |own+0xC8| < crashMaxRollSpeed:
    `req+0xD0 = 1` and timer += dt;
  - own+0xC0..+0xCC is the angular velocity in world axes (0x402D20 copies body +0x210), so
    the "roll speed" is its world Z component whatever the car's heading. The port keeps this.
  - else +0x76 = 1.
- 0x408710, per AI car:
  - each wheel's AI grip `car+0x1A10+w·0x150` = the request grip (0x776680) × the
    participant grip factor (+0x24, 0x404790; not for the player);
  - 0x98DC60 sets the vehicle inertia factor to crashInertiaFactor while the flip flag is on
    (drv+0x2DB0, [I] = `req+0xD0`), else 1.0. The factor (car+0x21C0) scales the third
    component of the inertia in the suspension step.
  - The same function has a player branch: all four player grips = 0.75 (0xDA8440) for
    3.0 s (0xDA8444) under a vfunc +0x20 == 0xCAFE90 condition. [I] Not analysed.

**Wobble mode 0x77CF10** (speed < crashMinSpeed).
- `req+0x84` = rtRetirementSpeed (global copy 0xE7A218), and brake cap `req+0xA0` = 0.15
  (0xE4D0D8).
- Amplitude `A = clamp(3 − 3·(v − 40)/(v_rt − 40), 0, 3)` m, where v is own speed and
  v_rt = rtRetirementSpeed.
  - That is 3 m at 40 m/s and above, falling linearly to 0 at v_rt.
  - Constants: −3 at 0xCF7718, 3 at 0xCB1790, 40 at 0xE4D0E0.
- Every 1 s (timer +0x78 reset to 1.0, 0xE4D0B8): offset +0x7C = random(−A, A) (0xA683B0),
  or 0 when A = 0.
  - `req+0x98` = that offset, and `req+0x9C` = FLT_MAX.
- PID gains +0x34/+0x38/+0x3C are scheduled by speed between 30 (0xE4D0DC) and 40 m/s from
  cfg+0x220/+0x234/+0x248 and the constants 2.0/−5.0. [V structure, I exact blend] They are
  fields of the behaviour itself, and no reader was found, so the port leaves them out [I].
- 0x77CF10 writes the grips 1.0 (front) and 0.3 (rear, 0xE4D0CC) to the request, but its
  caller 0x776B80 then copies the grip slots over them on every tick. The 0.3 of
  AI_AVOID_RECOVERY §4.4 therefore never reaches the car.

**blow_engine 0x401730.**
- It works on the vehicle's mechanical-damage levels (object 0x996120 = car+0xCDF0, getter
  0x99A4D0, setter 0x99A4E0):
  - level 3 (+0xC, engine temperature) = max(current, event `engine_damage` +0x7C);
  - level 2 (+8, radiator) = max(current, event `radiator_damage` +0x78).
- After 2 s it sets the damage gate drv+0x316D and finishes (state 4).
- The power loss is therefore the shared mechanical-damage model (MECHANICAL_DAMAGE.md §2).
  - Engine temperature 1 means power 0.7 and cut-out 0.82 at once.
  - Radiator 1 caps the temperature at 0.8, and the temperature then rises at 0.007/s × gain.

- The AI's own damage value own+0x11C is always level 3 of the vehicle (0x401080), so contact
  damage counts too once the gate is set.

visibility_loss never fires in the shipped game (row 583) [V static, D data, O recordings]:
- own+0x140 is not a smoke amount. 0x645940 returns material+0x230 of the ground under wheel 0:
  `visionBlocking` of the `<PARTICLE>` in `effects/particleMaterials.xml` (parser 0x5BBDC0, default
  0.5; copied per frame by the wheel inputs 0x6574F0 to wheel state
  +0x178 = per-car effect record +0x188). It ignores its argument and takes the first car of the
  effect list that has a body, so all drivers would read the same car.
- The file names the attribute twice, `DEFAULT` and `PAFX`, both 0.0. Every other material has 0.5.
- The test 0x77E8A0 needs value > `visibility_loss_tolerance_ratio` (`comiss`, `jbe` out). All four
  limits of that mapping are 0.5, and the evaluator 0x7A7A00 computes `(b - a)·t + a`, which is
  exactly 0.5 at any difficulty and characteristic. 0.5 > 0.5 is false.
- In 14 recorded races of the original (San Francisco, Milan, Detroit 8) no driver ever has this behaviour.
- For a changed file only: value falls from the material's at speed·vlDropoffStartTime (0.5 s) to 0
  at speed·vlDropoffEndTime (1 s), with the speed of the car ahead, and must still beat the tolerance
  (0x40BB00). Drive 0x78CC10 as in the table of §5. Not ported.

## 3. Drafting

- **AI draft** (score 4 = `behaviour_draft` 4th in the fire list; vtable 0xCF8E2C):
  - **Test** 0x77E0F0 (type 9): the nearest record ahead, with `r.rear − own.front` along own
    forward > 0, `r.speed > dfMinDraftSpeed` (cfg+0x518, built-in 22 m/s) and angle
    `< dfMaxDraftAngle` (cfg+0x52C, 0.175 rad) → fired with the id. dfRejectDistance
    (cfg+0x504, XML 25) is not used by the test.
  - **Score** 0x789D90.
  - **Drive** 0x789DD0: `req+0x98` = the target's signed lateral offset from the racing line
    (0x7A2C80), `req+0x9C` = dfOffsetMergeFactor (cfg+0x540, 2.5).
  - Nothing else: no desired speed, throttle or grip change [V].
  - `test_draft` is false in default and every other set [D]. **Not active in GRID races.**
- **Vehicle**: aero (0x9E1290, ported as `vehicle_driver_prepare::aero`) uses the car's
  own `+0xE10` drag coefficient, `+0x21C4` density and `+0x2214` downforce terms.
  - `+0xE10` is written only at 0xA0E210 (construction).
  - `+0x21C4` is written every frame by the car manager's inter-car factor `0x9B2330`
    through its car pointer array, which the earlier scan missed: this **is** the
    slipstream (section 2; `grid_world::slipstream`, L30).
- `slipStreamTime` (0xCB6D64) is registered at 0x45FABE with getter 0x418970 (`+0xB3FC`)
  among the commentary variables. No writer was found [I: unused speech variable].

## 4. Pacing and catch-up

### 4.1 Catch-up (`catchup.xml`) → engine torque [V]

**Config** (parser 0x90A590; object at game+0xC, config block +0x29C):

| Offset | Field |
|---|---|
| +4 | enabled |
| +8 | minDistance |
| +0xC | maxDistance |
| +0x10 | powerAtMinDistance |
| +0x14 | powerAtMaxDistance |
| +0x18 | minSpeed |
| +0x1C | minRaceDistance |
| +0x20 | render |
| +0x21 | renderOnCars |
| +0x22 | playerCatchup |
| +0x23 | higherClass |
| +0x24 | useLeadForMaxDistance |
| +0x2C | reverseEnabled |
| +0x30 / +0x34 | reverseMin/MaxDistance |
| +0x38 / +0x3C | reversePowerAtMin/MaxDistance |

The `config` is selected by a `user` name (0x90A790): `gw_N_star`, `rd_N_star`, `first_race`,
`*_h2h`, `*_touge`, `network` or `none`. Which name a Normal single race passes is [I].

**Position messages** (0x911690):
- leader distance → +0x2F0;
- reference distance → +0x2F4: the player's, or the leader's when `playerCatchup`;
- per-car entry `+0x10` (message +8; compared with minSpeed² [I speed²]) and `+0x14`
  race distance.

**Tick** (0x911590):
- `M = maxDistance`; with `useLeadForMaxDistance` and `leader − R ≥ M`, `M = leader − R`.
- Per car (0x90CCE0), with `R` the reference distance and `D` the car's distance:
  - `power = base (1)`.
  - `gap = D − R` (or `R − D` with playerCatchup).
  - **Ahead**: if `enabled`, `speed² > minSpeed²`, `gap > minDistance`,
    `D > minRaceDistance`, the class rule holds and the car is not the player: active,
    `power = clamp(lerp(pMin, pMax, (gap − minD)/(M − minD)))`.
  - **Behind**: otherwise, if `reverseEnabled` and `R − D > reverseMinDistance` (same speed
    and race-distance rules, not the player):
    `power = remap_clamped(R − D, revMin, revMax, revPMin, revPMax)` (0x40BB00).
- **Application** (0x5C5B50, while game +0x340): `f = 1`.
  - Then `f = catch-up power` if the car's entry is active (0x911630).
  - Then `f ×= choreographer power factor` (participant +0x20, getter 0x406190; 1.0 for the
    player).
  - `0x98F2D0(vehicle+0x17A0, f)` stores `clamp(f, 0.1, 2.0)` at engine +0xE8.
  - The engine torque 0x9B1B90 multiplies by it; already modelled in
    `grid-world::vehicle_propulsion` as `e + 0xe8`.

Shipped configs [D] (minDistance / maxDistance → power; reverse 50–400 m → 1.0–1.2 unless
noted):

| Users | Forward | Notes |
|---|---|---|
| gw/rd_1_star, first_race | −30 / 100 → 1.0–0.4 | useLead (gw/rd 1–4) |
| gw/rd_2_star | 50 / 200 → 1.0–0.45 | |
| gw/rd_3_star | 50 / 200 → 1.0–0.5 | |
| gw/rd_4_star | 100 / 300 → 1.0–0.6 | |
| gw/rd_5_star, gw/rd_6_star | disabled | the reverse boost still applies: the query and update run when `enabled` **or** `reverseEnabled` (+0x2A0 / +0x2C8), and 0x90CCE0's reverse branch tests only `reverseEnabled` [V] |
| *_h2h | −25…100 / 100…225 → 0.3–0.6 | reverse 50–200 |
| *_touge | | 5-star 100/250 → 0.75 |
| network | 100 / 500 → 1.0–1.2 | higherClass |

All use minSpeed 12 m/s and minRaceDistance 500 m.

### 4.2 Choreographer manager pacing [V]

**Manager fields** (0x401AA0, values from the `circuit` set [D]):

| Offset | Field | Value |
|---|---|---|
| +0xBDD | enable | |
| +0xBDE | remove_unsafe_retires | |
| +0xBE0 | removal_distance_crow | 125 |
| +0xBE4 | removal_distance_track | 350 |
| +0xBE8 | lapping_yield_distance | 50 |
| +0xBEC | team_mate_yield_distance | 25 |
| +0xBF0 | race_start_distance_1 | 100 |
| +0xBF4 | race_start_distance_2 | 750 |
| +0xBF8 | race_start_factor_1 | 1.05 |
| +0xBFC | race_start_factor_2 | 1.25 |
| +0xC00 | min_distance_offline | 0 |
| +0xC04 | max_distance_offline | 4 |
| +0xC08 | max_assist_inside | 0.25 |
| +0xC0C | max_assist_outside | 0.5 |
| +0xC10 | min_curve_offline | 0.001 |
| +0xC14 | fast_higher_classes | default true |

Per tick, after the reset (all non-player cars: power factor +0x20 = 1, grip factor +0x24 = 1,
B = 0, backwards flag drv+0x316C = 0):

- **Race start** (0x404C90), with `R` the player's race distance and `D` the car's:
  - If `R < D < race_start_distance_1`: **power factor = race_start_factor_1 (1.05)** and
    **B = 1** (corner speed ratio floor 1).
  - Otherwise B = 1 only for a faster class when `fast_higher_classes` is set.
  - If speed > 10 m/s:
    - `D < race_start_distance_2`: **grip factor = race_start_factor_2 (1.25)**;
    - else, if `|curvature| > min_curve_offline`: `lat` = own lateral offset from the
      racing line (0x40AE90); `assist` = max_assist_inside if `lat·κ ≥ 0` (inside) else
      max_assist_outside; **grip factor =
      1 + clamp(assist·(|lat| − min_off)/(max_off − min_off), 0, assist)**.
  - At ≤ 10 m/s the grip factor is 1.
- **Grip application** (0x408710, every AI car except the player): for wheel w = 0..3,
  `vehicle wheel(w)+0x80 = req grip[w] (req+0xB8 + 4w, via 0x776680) × grip factor`.
  - The ported tyre code reads that field as `wheel_history::Wheel::grip_scale`.
  - Request grips are racingGripMultiplier (touring 1.0; drift classes 1.4 [D]) or the
    mistake/lost_control overrides.
- **Conveyor belt** (0x403E20, one call per conveyor slot; `circuit` data [D]):
  - Data: min_grid_size 6, forwards_multiple 1.1, backwards_multiple 0.7, max_sleep_distance
    1000, forward places 2–3, backward places 0–1. `min_sleep_distance` is in the XML but has
    **no parser string**, so it is ignored [V].
  - States:
    - 1/3 sleep until the reference distance passes the slot threshold.
    - **2 forward**: target place = rand[2, 3]. Until the car's place (participant vfunc
      +0x10) ≤ target: **A = power factor = 1.1**.
    - **4 backward**: target = `N − rand[0, 1] − 1`. Until place ≥ target: **A = power
      factor = 0.7** and **drv+0x316C = 1**.
    - 5: power 1.1 while place > 0.
    - Reaching a target calls 0x4027B0 (next threshold [I]).
  - Effects of A (§4.3): corner speeds ×A (capped by each brake line's max speed) and engine
    torque ×A.
  - Live [V]: one of the 12 drivers had A = 1.1 at the F290 sample time.
- **Let-pass** (race drive 0x78EDF0 → 0x77C2C0): while drv+0x316C is set (backward conveyor
  car), any record whose front is behind own rear and within coLetPassDistance (cfg+0xB6C,
  built-in 30 m):
  - throttle cap = throttle_confidence × coLetPassThrottleRatio (cfg+0xB80, XML 0.8);
  - a side flag (`dot(D, own right) < 0`) goes to the race offsets 0x78A4D0 [I use].
  - The **block** test refuses to fire for that car (§5).
- Removal of unsafe retired cars [V static, F1923; ported, F1940]. With
  `remove_unsafe_retires` 0x4047E0 calls 0x401CB0 for every AI car that has retired and stopped
  (vehicle +0x2E64 = 3) unless it stands at a retire point (driver +0x2D19). While the player is
  more than `removal_distance_track` (350 m) away along the track and more than
  `removal_distance_crow` (125 m) in a straight line, the car is taken out of the world
  (0x9DE090: body to (100000, -100000, 0)), once (+0x2E68).
  - Seen in the original [O]: in 20 recorded San Francisco races of 27 December 2026 (12 cars) 19
    rivals retired and 18 of them went to (100000, -100000, 0). Five that were already more than 440 m away along
    the track went at 127-128 m in a straight line. Six already more than 125 m away in a straight line went at 314-366 m along
    the track, measured on the player's own path (good to some tens of metres). The others were
    beyond both limits when they retired and went within 0.1 s. The one that stayed retired 9 m from
    the player, 5 s before the race ended. +0x2D19 was 0 for all, so the exception is untested.
  - The first removal attempt comes one manager tick after the state change. The track distance is
    the progress-track gap, the shorter way round on a circuit (0x90BDB0). A finished rival (state 1) is never
    removed. 0x9DE090(0) also attaches every hanging part again (0x9D7C70, part state 2 to 0); a
    part that came off (state 4) stays where it lies.
  - The original's other readers of +0x2E68: a camera on such a car stands still (0x82C550), and
    the marshals count it as no incident (0x94A6E0). Neither the standings nor the damage pages ask.
  - Port: `ai_pacing::Field::take_wrecks_away` decides, `MultiRuntime::leave` carries it out, in
    the app, the race tool and the soak test alike. The car gets no controls and is no obstacle to
    the other drivers. Retired cars never leave the results.
  The lapping and team-mate yield distances are read by 0x404860 (AI_CHOREOGRAPHER_PORT.md §2.1).

### 4.3 Corner speed with A and B (0x792C80) [V]

`S = max(A · map[11] corner_speed_in_ratio, B)`, then `target = clamp(min + (max − min)·f·S,
min, max)` as already ported (AI_DRIVER_PORT uses A = 1, B = 0).

- A = 1.1 raises S only up to the brake line's max speed.
- B = 1 means every brake line's max speed.

### 4.4 Characteristics [V/D]

| Characteristic | Effect in shipped data |
|---|---|
| Speed_In | corner_speed_in_ratio, corner_brake_distance_factor (ported) |
| Speed_Out | corner_speed_out_ratio (`map[12]`): no reader (holder-pattern sweep 0x760000–0x7C0000 and driver-relative +0x3040 scan); throttle_corner_lift_start/end_angle: identical limits 0.01/0.03 → **no effect** |
| Mistakes | `mistake_probability` (random generator, off); choreographer weight `1 − Mistakes` (active) |
| Control | steering/pedal speeds, throttle_confidence, mistake factors/weights |
| Virtual_Performance | 0x405C30 reads the `ai_driver` database field (1.0 for the human). 0x5F9xxx passes it per car to 0xA00960, which stores `0.01·VP + 0.99·x` (0xCB0DE4/0xCB0DC8) in vehicle-manager slot `+0x4C0 + i·0x50` (+4). 0x9C7E30 only resets the record; the rail step 0x9C70E0 reads the blended value, and the rubber band 0x9C89F0 rewrites it each frame. **It drives the rail pace of the far cars in fields of more than 12 cars (physics LOD 0x9E6A90), not the AI driver or catch-up** ([AI_RULES_RE_2026_12.md](AI_RULES_RE_2026_12.md) §2). |

### 4.5 Leader / last place

- No grip/power scaling by place exists other than the conveyor's place targets and
  catch-up's leader-based max distance.
- Catch-up is player-relative.
- The choreographer prefers cars near the player and uses per-position chances.

### 4.6 Race manager details closed (row 38) [V unless marked]

This answers §8 Q4. §8 itself is left unchanged.

**Distance metric.**
- Every manager distance uses `participant progress vfunc +0x48 × lap length +0x80→+0x70`:
  - conveyor thresholds 0x4027B0;
  - conveyor compare 0x403E20 (0x4022A0);
  - race-start factors 0x404C90;
  - event windows 0x406CF0;
  - the reference in the runner 0x408E50.
- That is progress-track metres (F1249). The port measures the line arc and maps it to
  progress distance with `with_progress` (ai_pacing.rs ≈443–500). The module comment
  (ai_pacing.rs ≈14) still calls the line distance AUTHORED and is stale.
- Remaining AI-line use: the event ahead window (0x90BEA0) is a track distance on the same
  route (0x9094F0): 0..length on a circuit, signed and clamped to the length on a
  point-to-point route. The port follows it since F1716 (`track_ahead`).

**Conveyor configuration** (0x4014B0, struct at manager +0x24):

| Offset | Field | Default |
|---|---|---|
| +0 | min_grid_size | 20 |
| +4 | forwards_multiple | 1.0 |
| +8 | backwards_multiple | 1.0 |
| +0xC | minimum sleep distance (no parser string) | **1.0** |
| +0x10 | max_sleep_distance | 1.0 |
| +0x14/+0x18 | min/max_forwards_place | 0 |
| +0x1C/+0x20 | min/max_backwards_place | 0 |

All the 1.0 defaults are one `movss` of 0xCAF888. The port's comment "stays 0"
(grid-formats ai.rs ≈679) is wrong by 1 m, which does not matter in practice.

**Conveyor start 0x407940.**
- Runs only when the grid has at least min_grid_size cars, and only when 0x403D80 returns
  false.
  - 0x403D80 returns true when every participant's class drv+0x2E58 is in 1..4, and also
    reports the player's class.
  - Class buckets are LMP1 1, LMP2 2, GT1 3, GT2 4, other 0 (LE_MANS.md, written by
    0x5ED920).
  - So the conveyor is off in fully classed (Le Mans class) fields and on otherwise. This
    rule replaces the port's AUTHORED "single-class field".
- Slots (record 0x1C bytes):
  - the car on grid slot drv+0x2E4C = RNG(0, n/3) gets state 3: sleep, then drop back;
  - the car on slot RNG(2n/3, n−1) gets state 1: sleep, then push forward;
  - each then gets a sleep threshold from 0x4027B0.
  - Grid slots are 0-based.
- Special drivers: a participant whose driver id (drv+0x9D8) is special in the AI manager's
  map (Ravenwest, or the team mate in his favourite discipline; AI_CHOREOGRAPHER_PORT.md
  §2.1) gets state 5, and no front/back slots are added for it.
- Every slot requires participant AI type +0x6C == 1.

**Conveyor update 0x403E20** (per slot, through 0x4041A0):
- States 1/3: once the race distance exceeds the threshold:
  - 1 → 2 with target place RNG(min_fwd, max_fwd);
  - 3 → 4 with target place `count − RNG(min_back, max_back) − 1`. The count covers every participant of
    the race, the player included: 0x669E80 stores the length (0x9AD030) of the participant list at race+0x218C
    in the race block, and the participant's +0x10 points to that block (0x401280, holder+0x20) [V].
- State 2: while the place (vfunc +0x10) is above the target, power (participant +0x20) =
  drv+0x3154 = forwards_multiple. Once reached, → 3 with a new threshold.
- State 4: the same with backwards_multiple and the backwards flag drv+0x316C. Once reached,
  → 1.
- State 5: while the place is > 0, participant +0x20 = forwards_multiple, and drv+0x3154
  stays 1.0.
- Threshold 0x4027B0 = race distance + RNG float(+0xC, +0x10), that is
  uniform(1.0, max_sleep_distance).
- **Place convention**: 0-based [I strong]. State 5 tests `place > 0` to mean "not
  leading", and the start slots are 0-based grid indices.

**Race-start factors 0x404C90.**
- R = reference distance, D = car distance.
  - When R < D < race_start_distance_1 (+0xBF0): power +0x20 = factor_1 (+0xBF8), B = 1.
  - Otherwise, with fast_higher_classes (+0xC14), a fully classed field and car class <
    player class: B = 1. Otherwise B = 0.
  - B goes to drv+0x3158.
- Grip +0x24, at speed > 10:
  - D < race_start_distance_2 (+0xBF4) → factor_2 (+0xBFC);
  - otherwise the off-line assist when |κ drv+0x2E3C| > min_curve_offline (+0xC10);
  - else 1.0.
- The port's `grip_factor` matches.
- Inside side: lat = 0x40AE90 = dot(car position − nearest line point, the line's side
  vector). Inside when lat·κ ≥ 0 (+0xC08), else outside (+0xC0C).
  - The side vector and κ come from the same line frame, so the rule needs no sign
    convention.
  - Which way the side vector points cancels out. The port's `grip_factor` tests the same
    product with κ and lateral from one frame (F1718).
- The class rule `fast_higher_classes` is ported (2026-12-10, `faster_class`): B = 1 for a
  car whose class drv+0x2E58 is faster (lower lemans_sort_order) than the player's in a
  fully classed field. The classes come from each car's database `lemans_sort_order`
  (`series::lemans_sort_orders`).

**Event runner 0x408E50** (selection 0x408AB0 → 0x406CF0, fire 0x406EE0).
- Running event at manager +0xBD0, its state at event +0x5C, its car at +0x60.
- Each tick:
  1. The running event updates (vfunc +0x10).
     - State 3 returns at once: no new selection while an event executes.
     - States 2 and 4 stop the event (vfunc +0xC) and call fire(state == 4) on the recorded
       trigger (+0xBD4). Only a finished event counts (count++, weight × 0.5, timers);
       0x4060D0 then re-arms the trigger with the event "invalid".
  2. The selection runs over all triggers. The first trigger with a selected candidate
     whose event can start (vfunc +4: speed ≥ min_speed) wins.
     - A different trigger replaces the recorded one, and the old one is re-armed.
  3. If the running event is in state 1 and the tick's selection is **not the same event on
     the same car**, it is aborted (vfunc +8, mistake 0x4018D0 clears pending). That
     includes a tick with no selection at all.
  4. A new selection in state 0 starts: vfunc +0xC, car, state 1, vfunc +0x18.
- So a pending mistake survives only while its trigger keeps selecting the same car every
  tick: reference inside the arming window, target in (min_ahead, max_ahead), target ≥
  min_speed.
- Order in one tick [V]: the running event first; with one in state 3 nothing else runs, so the
  triggers and their timers stand still. Then every trigger either rolls (event "invalid",
  0x4059F0) or selects (0x406CF0), never both; the ones after the winner still roll and expire.
  The recorded trigger +0xBD4 outlives an aborted event and clears when an event ends. Ported in
  F1758; before that the port left a replaced trigger pending, rolled during a running event
  and stopped at the first winner.
- Abort-on-no-selection is ported (2026-12-10, `runner_aborts`): a state-1 event is
  aborted unless the tick selects the same trigger, event and car.

Not closed statically:
- why paced fields have about 4.7× the contacts. Candidates:
  - B = 1 lifting the corner-speed floor (§4.3) for cars just ahead of the player;
  - the race-start grip factor_2 in the opening metres;
  - the conveyor's forwards_multiple.
  An A/B with each factor removed is needed.

## 5. Remaining behaviours

Scores from `ai_behaviour_fire.xml` [D]; test flags from `ai_driver_config.xml default` [D].
Sizes are rough Rust estimates for `ai_driver.rs` plus the boundary.

| Behaviour (score) | Test (default) | Score fn | Drive | Port size |
|---|---|---|---|---|
| race_damaged (9) | retire 0x784560 +0xE: damage ≥ 0.5, **only with drv+0x316D** (on) | 0x78A690 | 0x799FB0: req+0x84 = 50 m/s, +0x7C = 0.6, merge raOffsetMergeFactor. Every 1 s (or when 0x77C690 says so), 0x797F00 picks the nearer track limit (types 3/4, 0x796B30; random side without gates) → req+0x40 = that limit line, req+0x98 = ±(own halfW + 0.5) [I: offset relative to the limit line] | S, ~60 lines + limit-line reference; needs blow_engine |
| retire damage branch (10) | retire +0xD (damage > damage_retirement_ratio, gated as above) or failures | 0x78B300 | 0x79C6E0 → 0x79A090 retire point at rtRetirementSpeed 15, stopping brake 0x788A90 | S–M, ~80 |
| controlled_stop (20) | stop 0x77E7D0 (view invalid / mode names) and +0xC slow (on) | 0x78AA50 | 0x78AA90: force brake, req+0x98 = view+0xE0, no-steer when slow | XS, ~20 (the port has force brake / no-steer) |
| lost_control (21) | 0x77ED50 failure bytes, speed > 20 m/s; or spun and spinning fast (on) | 0x78B180 | 0x776B80: crash 0x77D200 / spin reverse / wobble 0x77CF10 (AI_AVOID_RECOVERY §4.4) | M–L, ~200; needs failure bytes and inertia factor |
| visibility_loss (6) | 0x77E8A0: a record ahead within vlViewHalfWidth (3 m) of our nose line and closer than speed·vlDropoffEndTime (1 s), whose `+0xF8` (own+0x140 from 0x645940, `visionBlocking` of the ground material, §2.9) > visibility_loss_tolerance_ratio (`map[40]`) (**on**) | 0x78CBD0 | 0x78CC10: offset = view+0xE0 ± dt·tgOffsetMergeFactor, merge tgOffsetMergeFactor; side re-chosen by 0x77EDB0 every 1 s or on target change (activate 0x7776F0) | none: never fires with the shipped data (row 583) |
| block (7) | 0x77D8D0 (**off**): not the backward conveyor car (drv+0x316C), \|κ\| < blMaxTrackCurvature (0.01), a car behind closing by < blMaxSpeedDifference, distance in (blMinDistance 1, min(blMaxDistance 20, blDistanceSpeedFactor·v)) | 0x788E70 (hold 1 s) | 0x792B90 modes 0x77B690 / mirror 0x788F10 (AI_OVERTAKING §9) | M, ~120; data-gated off |
| draft (4) | 0x77E0F0 (**off**) | 0x789D90 | 0x789DD0 (§3) | S, ~50; data-gated off |
| let-pass (race 1) | race drive 0x77C2C0 | – | throttle cap × 0.8 near a car behind (§4.2) | XS once the conveyor exists |

## 6. Live cross-check (earlier read-only dumps) [V live]

- `drivercfg.bin`: mkNumBrakeLinesBeforeMistakes 3, generateMistakes 0, trafficBehaviour 0,
  wheelLockedSpeed 1.0.
- Mistake slots: as in §2.2. No pending or active mistake in the snapshot. Spin duration 3,
  other duration 5.
- Pacing block: A = 1.0 for 11 drivers and **1.1 for one** (conveyor forward). B = 0. Backward
  flag 0. Damage gate 0. Request grips 1.0 (touring racingGripMultiplier). `req+0xB4` 0.

## 7. Port plan for `crates/grid-tools/src/ai_driver.rs`

Order by gameplay impact; every step keeps solo/no-player runs bit-identical (all factors 1,
no reference car → no events).

### 7.1 Data

- `grid_formats` readers, private-file driven like the existing AI data:
  - `catchup.xml` configs (§4.1 table; select by an explicit user name, the names per mode are in
    AI_CHOREOGRAPHER_PORT.md §1);
  - `ai_choreographer.xml` set by discipline: manager, conveyer_belt, events, triggers with
    positions.
- `ai_vehicle_config`: mistakePowerSpinRearGrip, mistakeBrakeLockGrip,
  mistakeEntrySpinRearGrip, crash*, racingGripMultiplier.
- Driver config: generateMistakes (false), mkNumBrakeLinesBeforeMistakes (3),
  coLetPassDistance (30), coLetPassThrottleRatio, crMaxTrackCurvature, df*, bl*, vl*.
- Mappings 33–40 (mistake_* and visibility_loss_tolerance_ratio). The Mistakes
  characteristic is already loaded (F297).

### 7.2 Vehicle boundary (new, small)

Per AI car per tick, after the AI update and before the vehicle step:
- `wheel(w)+0x80 = request.grip[w] × manager.grip_factor` (wheel order RL, RR, FL, FR =
  req +0xB8..+0xC4);
- `engine+0xE8 (vehicle +0x1888) = clamp(catch-up × manager.power_factor, 0.1, 2.0)`;
- `+0x21C0 = crashInertiaFactor` while flipping, else 1.0.

These are fields the ported vehicle already consumes (`wheel_history` grip_scale,
`vehicle_propulsion` e+0xE8, suspension +0x21C0). The player car is never written.

### 7.3 Race manager (new `ai_pacing` module or `race.rs` extension)

- Reference = the player car (or a designated car in headless validation).
- Race distance in progress-track metres from the finish gate (`ai_pacing::Metric`: the AI
  line arc mapped linearly between the gates' projections onto the line; the finish gate keeps
  its file distance of 0–72 m, which cancels in the differences). Routes without a
  circuit progress file, such as point-to-point runs and drift freestyle, keep the AI-line
  distance.
- Per tick, in the original order:
  1. reset;
  2. conveyor (only for grids ≥ min_grid_size; one slot [I count]);
  3. choreographer triggers;
  4. race-start/assist;
  5. then catch-up (§4.1).
- Expose to `AiDriver` per car: `a` (corner-speed scale), `b` (floor), `backwards` (let-pass
  and block suppression), `damage_gate`, and the pending-mistake commands.

### 7.4 Mistakes in `AiDriver`

- `MistakeSlot { pending, pending_timeout, active, timer, wheel, line_id, counter }` with the
  per-driver RNG (AUTHORED LCG as elsewhere, labelled).
- Update after the behaviour drive. On a new brake line: clear active 0–3/6. Random draw only
  if `generate_mistakes` (false by default).
- Activation hooks:
  - brake-line trigger (2/3) and brake-line braking (0/1/6) in the existing brake-line code;
  - brake_spin in the controls when brake-line braking with a speed excess in (8, 12);
  - powerout_spin in the throttle limiters when past the line, prev throttle > 0.6 and
    v > 10.
- Effects:
  - early/late trigger factors (pending);
  - heavy/light pedal floor/cap (active);
  - powerout forces throttle 1 as a max after the limiters;
  - grip overrides;
  - cancel below 10 m/s.

### 7.5 Behaviours

1. lost_control (crash/spin/wobble) with failure bytes from blow_tyre.
2. race_damaged + damage retire gated by blow_engine (engine damage stays a recorded value
   until engine damage is modelled; DAMAGE_BEHAVIOUR_CHECK notes damage does not yet cost
   power).
3. controlled_stop.
4. visibility_loss: nothing to port, it never fires with the shipped data (row 583).
5. block and draft behind their (false) test flags.

### 7.6 Validation (headless `grid-opponent-race`, plus unit tests)

1. **Regression**: solo laps bit-identical; 12-car run without a reference car identical to
   F301 except for catch-up/assist when explicitly enabled.
2. **Unit**: catch-up power tables:
   - `rd_3_star`: gap 50 → 1.0, 125 → 0.75, 200 → 0.5;
   - behind 50 → 1.0, 225 → 1.1, 400 → 1.2;
   - useLead extension;
   - clamp 0.1–2.0.
   Off-line assist: 2 m inside/outside at κ 0.01 → 1.125 / 1.25. Race-start factors by
   distance.
3. **Unit**: mistake activation windows; durations 3/5 s; 60 s pending timeout; brake_lock
   wheel range [0, 4); new-line clearing; cancel < 10 m/s; weights pick order with the live
   weights.
4. **Scenario**: player = car 11 at the back, 12 cars, 3 laps, fixed seed.
   - Trace per car A, B, grip factor, power factor, conveyor state/place and choreographer
     armings/windows/candidates/fired events.
   - Expect:
     - one car cycling forward to places 2–3 and back;
     - opening-lap grip 1.25;
     - major/minor errors firing on cars 0–250 m ahead of the player;
     - spins handled by recovery.
   - Compare contact counts and finishing spread with F300/F301.
5. **Scenario**: forced blow_tyre at 60 m/s → lost_control crash mode → retire; at 30 m/s →
   wobble at 15 m/s → retire.
6. **Live** (read-only, extend `tools/trace_grid_ai_avoid_recovery.ps1`): sample
   drv+0x3100..+0x3150 and +0x3150..+0x3170 and participant +0x20/+0x24 per frame over a
   race.
   - Confirm conveyor states and places, race-start factors, catch-up powers (engine +0xE8)
     and choreographed mistakes, including the catch-up user name.

### 7.7 Port plan for rows 37 and 38 (from §2.9 and §4.6)

All of it is data-driven (vehcfg, cfg, choreographer XML, vehicle words) and applies to
every track and car.

Status after the port (2026-12-10): items 1, 2, 4, 5 and the spin mode are ported; 8, 10
and 11 are ported; 9 is ported, state 5 since F1718.
Items 3, 6 and 7 followed later (below the list). Item 12's unit tests exist;
its race checks are in the row 37/38 log entry.

Row 37, `crates/grid-tools/src/ai_driver.rs` (line numbers as of 2026-12-10; the file is
changing, so find the functions by name):
1. `mistake_update` ≈5145–5190: remove the permanent `g.min(FAILED_WHEEL_GRIP)` from every
   behaviour.
2. `activate_failure` ≈5001 / `drive_failure` ≈5038, lost_control outside crash mode: set
   the first failed wheel's grip to 0.1 and the others to 1.0, with the byte → slot map of
   §2.9 (RL, RR, FL, FR is already the port's order). Leave the grips alone in retire.
3. Load vcfg 0x518–0x61C into the fault parameters (≈1400–1440) and port crash mode as in
   §2.9:
   - full brake and grips until |slip| > crashSpinAngle;
   - the flip request while |slip| > crashFlipAngle, for at most crashFlipTimeout s,
     aborted when |roll speed| ≥ crashMaxRollSpeed;
   - the vehicle inertia factor (+0x21C0) = crashInertiaFactor while flipping.
   The crash steering PID gains are the vcfg crashPid* values.
4. Wobble ≈5060–5070:
   - `A = clamp(3 − 3(v − 40)/(v_rt − 40), 0, 3)`, offset = uniform(−A, A) every 1 s;
   - desired speed = v_rt, brake cap 0.15;
   - drop `deviation_large` and the WOBBLE_REAR_GRIP write until its source is found.
5. `fault_scores` ≈4900: add the spun-and-fast branch, where the spun test fires and the
   yaw rate about the car's up axis is > coSpinSpeed (cfg+0xB94, 1.6 rad/s). Fix the doc
   comment.

Row 37, `crates/grid-tools/src/ai_pacing.rs`:
6. BlowTyre ≈1170: also set the vehicle's wheel `+0x7C` and deflated byte car+0x22E0+w.
   The existing `grid-world` wheel_deformation path then gives the rim radius (current
   radius = deflated radius).
7. BlowEngine ≈1176: also write the vehicle levels:
   - `vehicle[(0xCDF0+0xC)/4]` = max(current, engine);
   - `vehicle[(0xCDF0+8)/4]` = max(current, radiator).
   The mechanical-damage model then reduces power. `r.damage` stays the gate input.

Row 38, `crates/grid-tools/src/ai_pacing.rs`:
8. Module comment ≈14: the race distance is already progress-track metres (F1249); remove
   that AUTHORED item.
9. Conveyor start ≈678: instead of the authored single-class rule:
   - require that not every participant has class 1..4 (drv+0x2E58 from lemans_sort_order),
     and AI type 1;
   - add state-5 team-mate slots when teams exist;
   - threshold uniform(1.0, max_sleep_distance) (≈705, ≈905).
10. Runner ≈1065: also abort a state-1 event on a tick with no selection, as 0x408E50
    does (a different selection already aborts).
11. `race_start` ≈952: add the `fast_higher_classes` B rule (class < player class in a fully
    classed field).
12. Validation:
    - unit tests for the conveyor-gate truth table, abort-on-empty-selection and the wobble
      amplitude at 15/30/40/60 m/s;
    - a forced blow_tyre at 60 and 30 m/s on two tracks (crash → retire, wobble → limp);
    - a forced blow_engine checking the power level;
    - a paced against unpaced contact count with the B, factor_2 and conveyor factors each
      disabled (row 38's 4.7×).

Spin mode (0x78B1F0 +0x75, ported with item 5): when lost_control activates below
crashMinSpeed with the spun test fired and the yaw rate above coSpinSpeed, the drive sets
all four grips to 1.0 and the reverse request (req+0xAF, `request.reverse`).

Ported later (row 37):
- Item 3, crash mode: `ai_driver::crash_drive` (0x77D200) with the gains for one tick, the end
  of braking above crashSpinAngle, and the flip request. `set_ai_inertia` writes the factor to
  car+0x21C0 for every AI car on every tick.
- Item 6, blow_tyre: `source_vehicle::Runtime::blow_tyre` is the damage-state apply 0x9DE440:
  tyre event, flag car+0x22E0+w, deflated radius, wheel geometry through 0x9BB1E0. The car
  sinks onto the rim at once.
- Item 7, blow_engine: `raise_engine_damage` raises car+0xCDF8 (radiator) and +0xCDFC (engine),
  and the shared mechanical-damage model takes the power from there. The race_damaged and
  retire tests read car+0xCDFC, so contact damage counts too.

## 8. Open questions

1. Answered (F1273): the pass check 0x78F6F0, the follow setup 0x789700 and
   the yield test 0x77B7D0 compare record +0xFC with 0, which only the player's car has.
   Between AI cars they pass on room alone, drop the alongside car as follow target and
   never yield (AI_OVERTAKING §5.1). Remaining readers (scan point, retire-stuck, avoid,
   attempt_overtake oncoming) and status 4 = midnight-touge traffic [I] are listed in §1.
2. The caller of the car-adapter failure setter 0x40B640 and its link to `wheel+0x7C`.
3. Settled: the catch-up `user` names (AI_CHOREOGRAPHER_PORT.md §1).
4. The conveyor slot count, slot setup, 0x4027B0 threshold rule and the place convention
   (0- or 1-based).
5. Answered: own+0x140 / 0x645940 is `visionBlocking` of the ground material, not smoke (row 583).
6. Answered ([AI_RULES_RE_2026_12.md](AI_RULES_RE_2026_12.md) §2): 0x9C7E30 resets a reduced-mechanics record; VP
   feeds the rail pace of far cars in fields of more than 12 (port: row 359).
7. Lap length answered ([AI_RULES_RE_2026_12.md](AI_RULES_RE_2026_12.md) §1.3): route+0x70, the circuit's
   total_distance or the start-to-finish split distance (port: row 357). Participant status 4
   is still open.
8. Answered ([AI_RULES_RE_2026_12.md](AI_RULES_RE_2026_12.md) §3): race_damaged takes the nearer limit line
   (0x797F00); the retire branch has its own side rule 0x798090 (port: row 358).

## 9. Evidence (private)

- **Decompilation** (Ghidra 12.1.4 headless `-readOnly -noanalysis`, script
  `local/ai-choreographer/scripts/GridRangeDecomp.java`, runner
  `local/ai-mistakes/scripts/decomp.ps1` with `-Project` for the idle copy):
  - `local/ai-mistakes/decomp/m1`: 0x5C5B50, 0x77A450, 0x794310, 0x90A590, 0x911630,
    0x911690, 0x9134F0, 0x916730, 0x9169D0, 0x4061D0;
  - `m2`: 0x911530, 0x90DA20, 0x5C5B50;
  - `m3`: draft 0x77E0F0/0x789D90/0x789DD0; block 0x77D8D0/0x788E70/0x792B90/0x77B690/
    0x77B700/0x788F10; race_damaged 0x78A690/0x799FB0/0x797F00; controlled_stop
    0x78AA50/0x78AA90; visibility_loss 0x77E8A0/0x78CBD0/0x78CC10/0x7776F0; tests
    0x77EC80/0x77ED00; retire 0x78B300/0x79C6E0/0x79A090; 0x98DFE0.
- **Reused**:
  - `local/ai-choreographer/decomp/c1` (0x401000–0x40C000 and 0x909000–0x90C000: event,
    trigger, manager and conveyor functions);
  - `local/ai-research/decomp/drv1..drv8`, `map5`, `ra2`;
  - `local/ai-avoid-recovery/decomp/a1..a3`.
- **Disassembly**: `local/ai-mistakes/glue.dis` (0x401000–0x40C000), `cu.dis`
  (0x908000–0x91C000), `race5b.dis` (0x5B0000–0x5D0000).
- **Helpers** (`local/ai-mistakes/scripts/`):
  - `pe.sh` wraps the hash-guarded `pe.py`, `q.py`, `calls.py`, `fl.py`, `strs.py`;
  - `names.py` (index table);
  - `vt.py` (vtable search);
  - `substr.py` (string search);
  - `holder.py` (mapped-holder reads);
  - `live.py` / `live2.py` (re-decode the F290 dumps).
- **Data**: `local/ai-choreographer/xml/{ai_choreographer,catchup,ai_behaviour_fire}.decoded.xml`
  and `local/binxml/captured-dependencies/decoded-009/010/011.xml`.
