# Flashback

17 October 2026, Claude Code. How the original's Flashback works and the port in the playable app
(`crates/grid-tools/src/flashback.rs`, `crates/grid-app/src/flashback.rs`). Static research only:
no live process, no input sent to the original. Builds on the replay system (docs/REPLAY.md).

Markers: **[D]** read directly from the executable or shipped data, **[V]** verified by a test or
run, **[I]** interpretation, **AUTHORED** the port's own choice.

## 1. Evidence

Private evidence in the main checkout's `local/flashback/` (not published):

- `difficulty-table.txt`: the `difficulty` table of `database/database.bin`, from the decoded
  `local/race-rules/data/database.json` (docs/RACE_RULES_RESEARCH.md decoders).
- `decomp/f1`…`f10`: Ghidra 12.1.4 headless pseudocode, `-readOnly -noanalysis` on the existing
  `local/phase3/ghidra-project`, with a copy of the replay session's helper
  (`ghidra/ReplayRefs.java`, `ghidra/run.ps1` writing to `local/flashback/decomp`).
- Small new private scripts, run with the bundled Python 3.12.14 `-I`: `strva.py` (string virtual
  address and its absolute references), `rd.py` (constants), `vt.py` (pointers into a code range,
  for vtables), `dis.py` (Capstone 5.0.6 from `local/tools/python`), `scan_used.py`,
  `scan_award.py`, `scan_call.py` (instruction scans).
- The pause-menu session's decoded `system/states.bin` / `system/flow.bin`
  (`local/pause-menu/states.xml`, `flow.xml`) and `language/eng.tsv`.

All addresses are of the hash-pinned unpacked image `local/compatibility/grid-unpacked.exe`
(SHA-256 `aac46a64…`, docs/REPLAY.md).

## 2. Findings

### 2.1 How many

- `database.bin` `difficulty` [D] has 24 rows, career rank 1..4 × star level 0..5, with
  `available_flashbacks` and `flashback_bonus`:

  | Star level | Name (`difficulty_N`) | Flashbacks |
  |---|---|---|
  | 0 | Basic | 5 |
  | 1 | Normal | 4 |
  | 2 | Serious | 3 |
  | 3 | Savage | 2 |
  | 4 | Extreme | 1 |
  | 5 | Ninja | 0 |

  The count is the same for every rank. `flashback_bonus` is 3000 / 12000 / 30000 / 60000 for
  rank 1 / 2 / 3 / 4 (rookie, pro, expert, international). The port's free-race AI difficulty 0.606
  is the rank-2 Normal row (`ai_ratio` 0.606), so a race has **4** flashbacks, as the owner's
  reference race options showed ("Normal / Random grid / 4 Flashbacks", docs/REFERENCE_RACE.md).
- The flashback manager is set up before the race by 0x6AF7C0 (called from the free-race
  options 0x4D5420 and a career state 0x58ABC0) [D]:
  - maximum = `available_flashbacks`, except **0 in Pro Mode** (`pro_mode` data, 0x4D5420
    passes `pro_mode == 1`) for mode 0, and 0 for a mode 4 (not identified; [I] a network or
    special mode);
  - used = 0; max award = `flashback_bonus`;
  - published to the UI data store as `flashback_manager_maximum` / `_used` / `_max_award`
    (0x6AA200), read back by 0x6AA260 [D]. The writer is reached from 0x6AF7C0 and from the
    thunk 0x6AF910, whose only caller is `StateNextRace`'s enter 0x58ABC0 (vtable 0xCD96E0). That
    state takes the current event (mode object 0x640020, vfunc +0x80 = 0x63F320) and its current
    race (event vfunc +0x30 = 0x67DAE0, which indexes the event's race list with event+0x34
    through vfunc +0x28 = 0x826A20). If the race's vfunc +0x7C is true it calls 0x6AF910 and
    republishes the current manager; otherwise it calls 0x6AF7C0, which resets used to 0 [D].
    vfunc +0x7C is false in the base race class (vtable 0xCE9320, +0x7C = 0x55F930) and true in
    the multi-part race class (vtable 0xCE93F0, +0x7C = 0x6BF990, a shared "return true" stub
    that 155 other vtable slots also use), which itself walks a list of parts like an event (its
    +0x30 = 0x67DAE0, +0x34 = 0x7F7CE0) [D]. So each ordinary race of a multi-race career event
    starts with a fresh count, and only the parts of one multi-part race share it.
  - Which formats (round 6, row 64) [D]: the event's races are built by 0x660BF0 through a
    factory registry (0xE6DF50) keyed by the competition format's index in the format name table
    at 0xDB39CC: 0 `single_race`, 1 `single_demolition_race`, 2 `drift_battle`,
    3 `drift_grand_prix`, 4 `drift_freestyle`, 5 `pro_touge`, 6 `midnight_touge`,
    7 `test_offer_time_trial`, 8 `test_offer_speed_test` (the same 3/5/6 that
    `populate_loading_event` 0x4EF3B0 tests). The factories for keys 3, 5 and 6 (0x6723E0,
    0x672470, 0x672500, registered by the static initializers at 0x68F0A0, 0x68F100, 0x68F160)
    build the multi-part class (0x66CD80 around an inner object from 0x689260, 0x6892E0 or
    0x689340); every other key builds the base class 0x66BA00 directly. So the races of a
    **Drift GP**, a **pro touge** and a **midnight touge** event are multi-part races; single
    races, demolition, drift battle and drift freestyle are not.
  - The multi-part test is a property of the class, not of the part: `StateNextRace` asks the
    event's current race, which is the multi-part race for every one of its parts, including the
    first [D]. So no race of a Drift GP or touge event resets the manager: [D] the count is shared
    by all races of such an event and starts from whatever the manager held before (the previous
    race set up through 0x6AF7C0 or the free-race options 0x4D5420). [I] In a career that is the
    last ordinary race's state, `used` included; whether the original intends this or whether
    these formats never reach a flashback (the jump-in path was not traced for them) is open.
    Port: row 386. The event set-up 0x67BDA0 (mode vfunc +0x48: appearance
    fee, `draw_races`) runs once per event and does not touch the manager [D]. The reader
    is reached through the thunk 0x6AF900 only from the race reset 0x65B2C0 (§3.2).
- Remaining = maximum − used (0x6A2240) [D]. 0x4CAD80 allows a flashback when remaining ≥ 1
  (and not when `pro_mode` is set in a mode-0 race) [D].
- Using one: `used += 1` (0x6A2260) through 0x4CADD0, called only from 0x59AFA0 [D], the enter
  of a state in the replay state family that also sets the game mode and starts a screen effect;
  [I] `StateReplayJumpInPrepare`, the first state of the jump-in.

### 2.2 When it can be used

- Only from a replay that has a `jump_in` link [D flow.bin]: the Instant Replay in the race
  (`c_in_…`, `f_in_…`, `t_in_…`), the Instant Replay from the pause menu (`…_pause_…`) and the
  terminal-damage replay (`…_terminal_damage_loop`, string `terminalDamageFlashback`). The
  post-race View Replay (`c_post_replay_interface`, `full_replay="true"`) has none.
- The Instant Replay's update (0x57B220 / 0x57F630) follows `jump_in` when the Jump In action
  (0x1C) is pressed, 0x937150 allows it and 0x4CAD80 allows it [D].
- 0x937150 [D]: every registered recordable's "can jump in" (vtable +0x18; the TougeMode
  recordable returns true, 0x6BF990) must agree, and the replay time (+0x1B0) must not be
  within **0.25 s** (0xCE8828) before the event time (+0xA08, "EVENT TIME" in the replay debug
  text 0xD10580), when the event time is set. The event time is the live race time when the
  Instant Replay was entered (0x63EBC0 stores it) [D], so a jump-in at the live moment is
  refused. A first condition compares the replay's focus entry with an owner entity; not
  identified.
- The replay interface (0x542A00) shows the Flashback icon (`icon_jumpin`, `flashback_icon`, pad
  X, `buttonType="hold"`) enabled only when 0x937150 and 0x4CAD80 both allow [D].

### 2.3 How far back

- The jump-in works on the in-memory replay buffer (0x93DDA0 acts only when the buffer at
  +0x1A0 is the memory one) [D]; the Instant Replay starts 10 s back (0xDB4FEC) and can be
  rewound to the start of that buffer, 0x380000 bytes (docs/REPLAY.md 2.2) [D]. So a flashback
  reaches as far as the Instant Replay can be rewound.

### 2.4 What is restored

- 0x93DDA0 [D], the jump-in restore of the replay system:
  1. walks the memory stream back to the frame at or before the replay time;
  2. cuts the stream there (the write position is set to that frame, so recording continues
     after it and the abandoned future is overwritten);
  3. calls every recordable's vtable +0x1C until one fails.
- The recordables' interface [D] (TougeMode::Recordable vtable at 0xCE8218): +4 writes a frame,
  +8 reads one, +0xC/+0x10 are `serialiseState`/`deserialiseState` ("not supported on
  TougeMode::Recordable"), +0x18 "can jump in", **+0x1C applies the last read frame to the live
  object** (0x6314F0 copies the read values into the live touge state and clears its flags).
- So the original restores the live game from its replay snapshot of that frame [D for the
  mechanism; I that every system — cars with damage, loose parts and props (physics world
  rigid bodies), AI, timing, particles — is a recordable that applies its frame]. Whether the
  RNG state is a recorded value was not traced.

### 2.5 The transition and resume

From `states.bin` / `flow.bin` [D]: `jump_in` → `replay_jump_in_prepare` →
`flashback_flash1` → `flashback_flash2` → `flashback_flash3` → `osd_play_on` → `enable_ffb` →
`replay_jump_in` (`frameDelay="2"`) → back to the race (`c_in_race_transitions`; from the pause
menu through `set_audio_normal`).

| State | Sample | Camera | Effect | Time |
|---|---|---|---|---|
| flashback_flash1 | flashback_shot_1 | replay camera | IG_whiteout → FlashbackFX_01 | 1.0 s |
| flashback_flash2 | flashback_shot_2 | on-car camera | IG_whiteout → FlashbackFX_01 | 1.0 s |
| flashback_flash3 | flashback_zoomup | in-game camera | IG_whiteout → Effect_0000 | 1.0 s |

`affectPPS="true"`, `controller_id="ingame"` on all three. `StateReplayJumpInOSDCountdown` and
`StateReplayJumpInRestore` are registered state classes not used by `states.bin`.

**StateFlashbackTransition [D, static].** 0x579FE0 (vtable 0xCD82D0) loads the state; it was
called a cutscene command in REPLAY_DIRECTOR_RESEARCH.md, which is wrong. Fields:
`restoreInGameCamera` +0x50, `selectOnCarCamera` +0x51, `slowMo` +0x58, `playSample` +0x59,
`src_effect` +0x79 (default `Effect_0000`), `dst_effect` +0x99, `rampSlowMo` +0xB9,
`selectReplayCamera` +0xBA. The base loader 0x479EC0 reads `backLink`, `frameDelay`,
`timeDelay` and `affectPPS`; with PPS on it builds the PPS transition (0x60A520: the two effect
names and durations, controller `ingame`), with PPS off `timeDelay` becomes `dst_duration`.

- Enter 0x579D70 (after the base enter 0x479F60, which starts the PPS transition via
  0x5E8BE0): `restoreInGameCamera` calls 0x92D110(0,0) and restores the saved in-game camera
  (global 0xE6E000, 0x823360 → 0x82CFB0 on the car) and the car views (0x629490);
  `selectOnCarCamera` calls 0x92D110(0,0), saves the current camera index in +0x54 and selects
  the car's `replay_driver2` view (string 0xCD8304); `selectReplayCamera` calls 0x92D110(1,0)
  and 0x92D400(0). It sets global 0xE6E004 to the effect names (read by the camera visibility
  policy 0x607BC0 at 0x608447) and plays the sample (0x470A60). `slowMo`/`rampSlowMo` set the
  time scale 0x91CEE0 to the constant at 0xCAFCD4, else 1.0.
- Exit 0x579F70: 0xE6E004 = 0; `selectOnCarCamera` selects the saved camera again; time scale 1.
- Update 0x479FF0: with PPS on it waits for the PPS transition (state +0x48 = 4 or 6), then
  `frameDelay`, then `timeDelay`. Whether the 1 s runs during that wait is not known; the port
  takes 1 s per flash [I].

**The effects (`postprocess/effects.xml`, global) [D].** `IG_whiteout` (template Effect_0000):
contrast 0.5, brightness 0.75, maximum 0.75, a flat 0.75 grey. `FlashbackFX_01` (template
Effect_0000): contrast 1.2208, brightness −0.0649, colour 0.4156, tint 0.2987 of (255,127,1),
vignette 0.6623 black, shape 0.8571, scale (0.961, 1.0649), offset (0.0779, 0.2338), rotation 0,
transition 1. CheapFinalMerge applies ColourBalance as
`min(maxbrightness, lerp(mix(luma, c, colour) * pretint, vignetteColour, w) * contrast +
brightness)` with luma weights (0.2125, 0.7154, 0.0721), `pretint = 1 + tintAmount *
(tintColour − 1)` and no gamma; the vignette weight is `w = amount * smoothstep(z)`, `z =
saturate(saturate(q·q) / transition + 1 − 1/transition)`, where vignette.vsh gives `q = 0.89 *
scale * (shape * rotate(X, Y) + (−offsetX, offsetY))` from `X = 2u − 1`, `Y = 1 − 2v`
(disassembled with `tools/disassemble_grid_shader.py`; private outputs in
`local/flashback-fx/`).

PPS blend (round 4) [D]: the engine transition controller (update 0x86A910, curve 0x86A8A0)
takes t = 1 − remaining/duration and w = curve(t, mode): mode 1 is smoothstep (3t² − 2t³, mixed
with t by a factor), any other mode is t. Only 0x86A880 (never called) and the message handler
0x86AA20 set the mode; the PPS path does not, so PPS transitions are linear. The backend mix
(vtable 0xCF4938 slot 4, 0x8962A0) needs both effects on the same chain ("Effect chains not
identical, cannot mix parameters.") and 0x86AF10 mixes each chain parameter by id with weight w;
that each parameter class mixes as a lerp is [I]. Round 6 (row 64) did not settle it: 0x86AF10
matches the two chains' parameters by id (vfunc +0x14) and calls each target parameter's vfunc
+0x10 with both sources and the weight, but the engine's parameter classes carry no RTTI and a
sweep of vtables for a three-argument mix next to an id getter found none in the post-process
code, so the classes' mix functions were not located (a live breakpoint on 0x86AF10 would name
them). Effect_0000, IG_whiteout, FlashbackFX_01 and
TerminalFX_01 share chain Type2 [O]. A duration ≤ 0 sets the effect at once (0x5E8AB0). The
descriptor reader 0x60A520 reads `pre_wait` and `post_wait` both into +0x80, so the post wait
(+0x84) is always 0 [D]. The port's per-parameter linear blend (`Balance::lerp`) matches.

TerminalFX_01 (effects.xml id 20, template Effect_0000) [O]: contrast 1.7403, brightness −0.039,
colour 0, gamma 1.013, tintAmount 1 with tintColour (204, 0, 0), vignetteAmount 0.3247 with a
black vignetteColour. Its per-corner vignette colours and `vignetteBlendMode` are uploaded by name
(binder 0x748450) but no shipped shader declares them; the merge shaders read only
`vignetteColourTL`, which `vignetteColour` maps to [O]. So the effect is a red tint under a flat
black vignette, which the balance pass draws. `terminal_flash` (slowMo, IG_whiteout → TerminalFX_01
over 1 s) and `terminal_fade` (rampSlowMo, TerminalFX_01 → Effect_0000 over 1 s) run at the
terminal damage, before `terminal_damage_delay` (states.txt 191-195) [O]. slowMo sets the time
scale 0.1 (0xCAFCD4); rampSlowMo (0x57A140) sets min(0.1 + (2 × elapsed)², 1) [D]. The port
(`flashback::wreck_grade`, `post_race::wreck_time_scale`) draws the two blends on the viewer
camera and scales the game clock (`Time<Virtual>`) for the first 2 s of the wreck; whether the
states' clocks run on real or scaled time was not traced, and the port uses real time [I]. The
gamma term (1.013) is not drawn, as for the other effects.

### 2.6 UI, HUD and results

- The count shows on the replay interface's Flashback icon and on the race options screen
  (`race.flashback` with `flashback_number`, "FLASHBACKS AVAILABLE:" `flashbacks_available`) [D].
  No in-race OSD element for it was found in the front-end strings [I: there is none].
- Results: the bank screen has a "Flashback Bonus" line (`bank_rewards_flashback_desc`). The career's
  per-race recorder 0x66DB80 pays 0x6A22A0 of the manager, `(maximum − used) × max_award / maximum`
  (the whole award with no flashbacks), for each race the player finishes [V, F494;
  docs/CAREER_RESEARCH.md §3.1]. Round 5 [D]: 0x6A22A0 returns `maximum > 0 ? (maximum − used) ×
  max_award / maximum : max_award` in integer arithmetic (`flashback::Manager::award` matches);
  its callers are 0x66DB80 and 0x51FB90 (vtable 0xCCF460). 0x6A2290 only returns `max_award`
  (+0x18) and has no caller. A script/condition `usedFlashback` (0x418FE0) reads a
  per-race flag [D], [I] for stats/achievements (`fact_instant_replay_body` "[VALUE]
  Flashbacks"). The career port pays the bonus (F494): each career race reports the
  manager's `used` and `maximum` (`flashbacks` line of `career-race.result`). The race's manager
  still uses rank 2 for its published `max_award`; the career uses the event tier's row.
- `jump_in_confirm_title` / `_subtitle` ("Are you sure you want to resume the race from this
  point?") exist in the language file but no screen of `states.bin` uses them [D].

## 3. The port

### 3.1 Rules (`grid_tools::flashback`)

`AVAILABLE`, `BONUS`, `AI_RATIOS` (the table above), `star_level(difficulty)`,
`Manager { maximum, used, max_award }` with `remaining`, `available`, `use_one`, and
`time_allowed(replay, event)` with `EVENT_GUARD` 0.25 s. The app's manager is the rank-2 row of
the AI difficulty (4 at the default 0.606). Drift Battle's AI level uses the same table.

### 3.2 Exact restore by checkpoints and re-simulation (`grid-app` `flashback.rs`)

The port's replay frames hold presentation only, so they cannot be applied to the simulation.
The same end state is reached exactly another way (AUTHORED):

- **Checkpoints**: after a tick, every `CHECKPOINT_TICKS` = 250 ticks (4 s), a clone of the whole
  simulation: the player's `Runtime` and body geometry, the shared world (`MultiRuntime` with its
  cars, props, loose wheels and RNG states), the AI drivers, race manager (pacing), standings,
  autopilot, the event clock (`Trial`), the damage parts and the Drift Battle scorers. Checkpoints
  older than the in-memory replay window are dropped. Cloning is cheap where data does not
  change: the track geometry, surfaces, start states (also the deformation registration's) and
  car body geometry are shared (`Arc`), the route props' break state is copy-on-write.
  - Measured [V]: a 4-car checkpoint is 2.19 MB (counting allocator, harness, Donington); a
    12-car race with every car deforming is about 13 MB per checkpoint (mostly each car's
    0x21000-byte vehicle words and deformation owner). Peak working set of a 4000-tick (64 s)
    12-car scripted race: 1003 MB against 809 MB for the playable without Flashback (with a 2 s
    interval it was 1235 MB, which is why the interval is 4 s).
  - Packed words (round 3): each car's vehicle words and deformation owner (0x21000 bytes each)
    are moved out of the cloned runtimes and stored as the runs of words that differ from a shared
    copy, an earlier checkpoint's whole copy of the same car's words (a run ends at 4 equal words;
    more than a quarter changed stores the vector whole as the new copy). A jump-in unpacks them
    exactly (`packed_words_unpack_exactly`, and the per-circuit restore tests compare every tick).
    Measured [V] (`drive_flashback event=checkpoint approx_bytes`, settings/race.ini, 12 cars,
    the player's car deforming, windowed run): before, the tick-1 checkpoint copied 1757184 bytes
    of vehicle words and 135168 of deformation owner plus 1195148 of the rest (3.09 MB). Now the
    tick-1 checkpoint holds them as the shared copies (1.89 MB once) and the tick-250 checkpoint
    stores 20220 bytes of packed words: 1.22 MB a checkpoint. In the 3-car per-circuit tests a
    later checkpoint's packed words are 6.7–77 kB of 811 kB.
  - Packed solver rows (round 4): the contact solver's row pool (`manager.rows`, 192-byte rows
    that keep the pool's capacity between ticks) is packed the same way, as a third slot. Measured
    [V] (same run conditions, `local/replay-check-r4/grid-app.log`): the solver part of a
    checkpoint fell from 640952 to 1976 bytes, so a checkpoint is 576392 bytes (0.58 MB, was
    1.22 MB) after the tick-1 shared copies. The rest is the frames (182520), the bodies and
    contacts (132996), the other cloned state (238680) and the packed words (20220).
- **Force feedback** [D]: StateInstantReplay's enter 0x596A40 saves the FFB enabled flag (+0xA0)
  and calls `ffb_enable(0)` 0x7EB110, which empties the snapshot queue and the playing effects
  (0x7EADD0) and zeroes every device (0x7E8450); its exit 0x57B180 (vtable 0xCD8AC4 slot 10, the
  slot of 0x57F5C0 in StateTerminalDamageReplay's) calls it with the byte at +0x2E (round 4; round
  3 read 0x57B180 as `StateIngameEnableFFB`'s enter), and the jump-in flow runs `enable_ffb`
  after `osd_play_on`, two frames before the race resumes. The port holds `Driving::paused` for the
  replay and the flashes, which zeroes and stops the feed the same way (`Ffb::set_paused`), and
  feeds again on the first tick after the resume; the previous snapshot used for the gear event is
  kept in both. No change needed.
- **Player inputs**: `drive_tick` logs the player's controls and gear request of each tick.
- **A car reset from the pause menu** changes state outside the tick. It requests the reset
  job, which then runs inside the ticks (RESET_AND_RESPAWN_RESEARCH §6). A checkpoint of the
  changed state is taken at once and is used only for later frames, so ticks run again never
  cross the change. The change is detected at the same tick as a difference in the player's
  reset state, pose or velocity.
- **Jump-in** at replay time t: the frame at or before t [D] gives tick T; the checkpoint at or
  before T is restored and ticks up to T run again (`drive_tick`, damage parts, drift scorers)
  with the logged inputs; the AI is deterministic given its state. The simulation is
  deterministic, so the state equals the one the race had at T [V, 4]. At most 249 ticks run
  again, at most `RUN_BUDGET` = 8 ms of them per frame, while the first flash holds at full
  white. Measured [V]: 88 ticks of the 12-car deforming race in 552 ms, 86 ticks of the 8-car
  Drift Battle in 296 ms (real app, release).
- Then, as the original: the replay stream is cut after T (`Replay::cut`, `Stream::truncate`),
  later lap markers and director entries are forgotten, and recording goes on from T.
- Restart Race restores the race's flashbacks [D, round 5]: `StateRestartRace` (vtable 0xCDA208,
  enter 0x59B1B0) frees a list (0x655330) and posts the race reset message (0x5ACDC0, message
  vtable 0xCD83B8, with a byte from the state's +4); its handler, the race reset 0x65B2C0
  (registered at 0x679BE1 through 0x685990, and called by the race set-up 0x669700 at 0x669FD4),
  reads the manager back from the data store (0x6AA260 through 0x6AF900): the values published at
  set-up. The flow goes restart_race → decision_maker → prerace, not through `StateNextRace`
  (FRONT_END_FLOW.md). The port keeps the set-up manager (`Flashback::published`) and restores it
  on a restart (`four_flashbacks_at_normal_then_none`). A multi-race career event does **not**
  carry `used` between its races: `StateNextRace` calls 0x6AF7C0 for every race that is not a
  multi-part race (§2.1 above) [D]. The port builds `Flashback::new` for every race it starts
  (`flashback.rs`). Within a Race Day Pro Touge, switching from the first
  grid to the second clears the recording but carries the remaining
  allowance. Restart Race returns to grid one with the setup allowance.
  Carrying use between separately launched parts of a multi-part career
  event remains open (§2.1, row 386). (0x641BE0 is the multi-part class's destructor, 0x66CD80 its
  constructor and 0x670B20 a size function that calls it [D].)

### 3.3 Flow and UI

- Replay Jump In: F12 (keyboard preset 0) or pad X (preset 4's `Replay Jump In`), in an Instant
  Replay from the race, from the pause menu and from the wreck screen's replay; not in View
  Replay.
- Refused (logged as `drive_flashback … event=refused`): none left, not an Instant Replay, the
  race finished, within 0.25 s of the event time, the frame before the memory window, no
  checkpoint.
- Accepted: one is used (prepare), the state is restored, the replay holds at the jump-in frame
  (`Replay::freeze`, no replay input) for three 1 s flashes, 2 more frames, then the replay ends,
  the pause menu closes, the wreck screen is dismissed and the race resumes.
- Each flash plays its sample (`hud_sound`: `flashback_shot_1`, `flashback_shot_2`,
  `flashback_zoomup`), selects its camera (`Replay::flash_camera`, applied in
  `replay::frame_camera`: flash 1 the replay's own camera, flash 2 the player car's
  `replay_driver2` view, flash 3 and the 2 frames the in-game camera) and draws its post effect:
  `balance_pass` applies the original ColourBalance and vignette math (2.5) in display space
  after tonemapping, from IG_whiteout blending linearly to FlashbackFX_01 (flashes 1 and 2) or to
  the ordinary image (flash 3). The effect values are read from `postprocess/effects.xml` at
  install (log `drive_flashback … event=effects`); parameters an effect leaves to its template
  stay neutral, because the port's ordinary image stands for Effect_0000. The pass runs only
  while the camera carries `BalancePass`, so the ordinary image is unchanged. If the file cannot
  be read, the old white overlay is the fallback (`event=effects_unavailable`).
- The replay panel shows `F12 flashback   FLASHBACKS AVAILABLE: n` while a jump-in is possible,
  like the original's icon (AUTHORED plain text).
- Logs: `drive_flashback version=1 event=install|checkpoint|checkpoint_after_change|jump_in|restored|refused|failed|resume`.
- Effects: the replay shows the skid marks, wheel debris and tyre smoke of its time (REPLAY.md
  3.2). At the end of the transition (`replay_effects::adopt`) they stay as they are at the
  jump-in frame: the abandoned future's marks and smoke are gone, and the race lays on from the
  heads at that frame, with no mark across the rewind. While the re-run and the frozen session
  last, the live effect systems do not run (log `replay_effects version=1 event=adopt`).
- Diagnostics `flashback_capture = S` (`GRID_FLASHBACK_CAPTURE`): in the `replay_capture` Instant
  Replay, Jump In after S seconds; the scripted drive then continues from the jump-in frame.

### 3.4 Not restored or not ported

- Presentation only, kept from the abandoned future: sounds. Glass and light damage are drawn
  intact again and found anew from the restored deformation; shards are removed. Skid marks, tyre
  smoke and wheel debris are those of the jump-in frame (3.3).
- The transition's time scale (`slowMo` is off for the three flashes, so nothing is lost),
  the Pro Mode switch
  (no race options screen) and career money (Flashback Bonus).
- `drive_input` log lines after a jump-in go back in tick; `grid-soak replay-log` does not read
  `drive_flashback` lines yet.

## 4. Tests

- Unit: `grid_tools::flashback` (counts of the rows, Pro Mode, award, use until none, the
  event-time rule); `replay::stream` (`a_jump_in_cut_keeps_the_frames_up_to_it_and_records_on`);
  `flashback::transition_tests` (each flash starts white and blends to its destination effect;
  the replay, on-car and in-game cameras of the three flashes); `balance_pass` (the neutral
  effect leaves colours, the whiteout is flat grey, the vignette darkens the corners and leaves
  the centre); `grid_formats` `transition_balance_reads_vignette_and_leaves_template_parameters_neutral`.
- Asset (`--include-ignored`): `flashback::transition_tests::shipped_effects_and_every_car_on_car_camera`
  (the shipped IG_whiteout and FlashbackFX_01 values; every car's `cameras.xml` has
  `replay_driver2`).
- Asset (`--include-ignored`), the pause-menu race harness with the recorder and Flashback,
  3 AI cars, the player driven by keys as a function of the tick (throttle, weaving, braking):
  - `flashback::race_tests::a_flashback_resumes_the_race_on_*`:
    Donington, Nürburgring, Istanbul Park, Long Beach, Jarama; Lacetti and BMW in every field,
    the player's car alternating; at tick 900 the Instant Replay key, 1.4 s of rewind, Jump In.
    The jump-in frame is the one at or before the replay time, the stream is cut there, the
    restored state equals the reference race's at that tick, the transition takes 3 s and 2
    frames without a tick, and every tick up to 1300 equals the race that never flashed back
    (all cars' vehicle and physical words, lap, clock, standings, props, contacts, retirements,
    race manager, throttles). On Donington a pause-menu car reset at tick 160 lies between the
    checkpoint and the frame;
  - `…::a_flashback_in_a_drift_battle_restores_the_scores`: Long Beach route 1, BMW field,
    Drift Battle scorers included in the comparison;
  - `…::four_flashbacks_at_normal_then_none`: refused at the event time; four jump-ins (one from
    the pause menu, which closes); then none remain, Jump In does nothing; Restart Race gives
    them back.
- Real app [V], release, offscreen, `settings/race.ini` (11 AI, deforming) and
  `settings/drift-battle.ini` with autopilot, `--drive-ticks 900`, `replay_capture = 4`,
  `flashback_capture = 1`: jump-in from tick 900 to 338 (Drift Battle 336) from the checkpoint at
  250, the race resumes and drives to 900 again; every `drive_sample` line (pose, velocity,
  damage RNG, contacts) from the jump-in tick on is identical in both passes. The replay panel
  shows `F12 flashback   FLASHBACKS AVAILABLE: 3`.
- Interactive window: `tools/replay_window_check.py` with `--shots` across the flashes
  (`settings/race.ini`, 1280×800): the whiteout, FlashbackFX_01 on the replay camera, flash 2 on
  `replay_driver2`, flash 3 fading to the in-game camera, the race resuming 3 s after the jump-in
  (log `graphics_balance_pass active=true`).
- Race Day through Main: under the GPU lock, run
  `py -I tools/race_day_window_check.py target/release/grid-app.exe local/rewind-01 --field midnight-random --rewind`
  with a fresh output directory. `series` and `endurance` exercise larger
  fields. On each side of Pause Restart the checker uses the keyboard to
  enter Instant Replay and jump back into the race. It retires on the
  second restored timeline and opens Full Replay from Results. The end
  of that recording should be the last 30 Hz sample at or before
  retirement, with no discarded frames. Both attempts contribute their
  retained distances; only the one reaching Results can set a speed record.
  The race tracker restores its measures on resume, before another driving
  tick is required. Replay still owns its exit key on the first live frame.
  See F1618.
- `--paired retire --rewind` on the same checker jumps across the first
  sector on each leg. The old split must disappear before the new crossing,
  then the same driver clocks and signed gap must return. The two jumps
  should leave three and two uses on Normal. Field checkpoints include
  every car's split times. Pro Touge also saves both cars' open contact
  windows, counts, timing and penalty notification. Reconstruction advances
  the active leg through the same contact logic without dispatching results
  or changing grids. Field `--rewind` checks the keyboard acknowledgements
  for pause, stepping and camera cycling in Instant and Full Replay, plus
  slow motion and normal playback in Instant Replay.
- `--paired restart` exercises the same two crossings and restarts the
  whole event from Pause on the second grid. After the new countdown it
  uses a third Flashback, retires and returns to Main. On Normal expect
  three, two and three remaining after each use, the reverse and then
  the forward replay director, and only the completed first leg in the
  lap records. All three starts take place in the same race session.

## 5. Open items

- Memory (measured in round 5 with a counting allocator in a temporary test: live heap bytes held by
  one checkpoint, 5 cars at Donington, tick 600, deformation on): 1,295,048 bytes cloned whole,
  293,736 bytes packed (vehicle words, deformation owners and solver rows against the shared copy).
  Of the packed checkpoint, the cars' frames, bodies and contacts take about 46 kB, the shared
  world's live state (the multi-car world, shapes and the cars' private world copies) about
  160 kB; both are the race's live state at that tick, not data shared with the start, so further
  cuts would be a byte packing of the live world, not sharing. `Checkpoint::bytes` (the
  diagnostic sizes) is approximate. The earlier 13 MB was an estimate for 12 deforming cars (F366).
  Closed as settled (round 6, row 64): the remaining 0.29 MB is live state, not a sharing gap.
- The mode-4 exception, the focus condition of
  0x937150 and which replay state calls 0x93DDA0 were not traced.
- The vehicle recordable's own apply was not traced; [I] it restores the full car state like the
  touge one.
- A flashback from the wreck screen is wired but not covered by a test (a terminal-damage
  wreck needs a scripted crash).
- The PPS transition's blend curve and whether the 1 s of a flash counts while the PPS waits
  were not traced (linear and 1 s [I]). The flashes were not compared with the original (it is
  not run); `replay_driver2` frames the stands beside the car on the grid, not checked against the
  original's framing, and the replay OSD stays drawn during the flashes [I].
