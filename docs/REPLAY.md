# Race replays

17 October 2026, Claude Code. How the original records and plays back race replays, and the
port in the playable app (`crates/grid-app/src/replay.rs` and `replay/`). Static research only:
no live process, no input sent to the original.

Markers: **[D]** read directly from the executable or shipped data, **[V]** verified by a test or
run, **[I]** interpretation, **AUTHORED** the port's own choice.

## 1. Evidence

Private evidence in the main checkout's `local/replay/` (not published):

- `strings-exe.txt`: replay strings of the hash-pinned unpacked image
  (`local/compatibility/grid-unpacked.exe`, SHA-256 `aac46a64…`), made with `tools/scan_strings.py`.
- `decomp/r1`…`r13`: Ghidra 12.1.4 headless pseudocode, opened `-readOnly` on the existing
  `local/phase3/ghidra-project` (`ghidra/ReplayRefs.java` + `run.ps1`, a new private helper: references
  to an address, or the function containing it, decompiled).
- Instruction-level checks with Capstone 5.0.6 (`local/tools/python`), bundled Python 3.12.14.
- `cam-*.txt`: `route_0/replay_camera_config.xml` of the four circuits decoded with `grid-binxml`
  and `tools/binxml_tree.py`.
- The pause-menu session's decoded `system/states.bin` and `system/flow.bin`
  (`local/pause-menu/states.xml`, `flow.xml`).
- `ActionMap/actionMapPreset0.xml` (keyboard) and `actionMapPreset4.xml` (XInput pad).

## 2. Findings

### 2.1 Snapshots, not inputs

The original stores **state snapshots** and interpolates them; it does not re-simulate inputs:

- Each subsystem implements a `Recordable` with `serialiseState`/`deserialiseState` [D]: the strings
  "serialiseState not supported on TougeMode::Recordable" and "Failed to serialise data for
  component '%s'"; `pfx_recordable` for particle effects. The replay system's frame writer
  (0x93D000) begins a frame at the replay time and calls every recordable's write (vtable +4),
  keeping bytes-per-recordable statistics [D].
- Rigid bodies of the physics world (`neracing_physics_world_recordable.cpp`) are written as
  48-byte records with a rigid-body template index and an entity instance index, both below 1000
  ("Bad entity instance table index '%u' in replay data", "Bad rigid body template table index") [D].
- Playback (0x92F9E0) reads those records, decodes two stored transforms, converts both
  matrices to quaternions, slerps them with a polynomial arc approximation and lerps the
  translation, then sets the body's matrix [D]; the debug overlay prints `[interpolation=%f]` [D].
- The "recordable input class" string (`<!-- This file stores recorded inputs … -->`) belongs to a
  separate developer input recorder, not to the replay [I].

### 2.2 Rate and buffers

- **30 Hz.** All replay statistics are computed "@ 30Hz": "Avg. bytes/frame: %u [%u s per buffer
  @ 30Hz]", "DATA RATE (@30Hz): %u K/sec", "FILE INDEX: %u MAX INDEX: %u (allows for %u minutes
  @ 30Hz)" [D]. A frame is written per game update [D: 0x93DFE0 → 0x93D000]; the game update rate
  itself is 30 Hz [I, from these statistics].
- **Memory pool.** `system/updateMemoryMap.xml`: `<memorypool name="REPLAY" type="HEAP"
  size="7864320" …/>` (7.5 MiB) [D].
- **Two replay buffers** (0x9366F0 registers two handles):
  - an in-memory buffer constructed with 0x380000 bytes (3.5 MiB) at 0x64EDDF → 0x936670 [D]. Seeks
    clamp to its oldest time (0x91CC00 calls its vtable +0x1C) [D], so the Instant Replay can only go
    back as far as memory holds [I];
  - a disk-backed stream, `replay.pbf` in the per-user replay cache directory ("Failed to create the
    replay cache directory … Cache will be disabled"), opened with overlapped, unbuffered I/O
    (0x871D40, `CreateFileA … 0x60000080`) and created with the limit 0x7D000000 bytes
    (2 097 152 000) at 0x92E0E0 [D]. It holds the whole race for the post-race replay [I]. Old
    `replay_%08u.pbf` cache files are indexed by number [D].
- **Instant Replay length: 10 s.** `StateInstantReplayRewind` (enter 0x596C90) stores the float
  at 0xDB4FEC, 10.0, as the rewind; 0x63EBC0 seeks to `now − 10.0` (and 0x57F5C0 / the flashback
  path to `t − 10.0` with 0xDB4FE4, also 10.0) [D]. PAUSE_MENU.md earlier said 15 s; that was not
  sourced and is corrected here.

### 2.3 What is recorded

- Cars: through their entity components [D: per-component serialisation]. The vehicle
  component's fields are in §2.7 (row 348).
- Props and loose parts: the physics world's rigid bodies [D: `rigid_body`, `loose_part`
  strings next to the recordable code], so detached wheels (F355) are bodies like props [I].
- Particle effects: `pfx_recordable` [D].
- The replay setup (0x64ECD0) registers its recordables by name through 0x942460 [D, static]:
  "skidmarks" (SkidmarksPlugin+0x78), "pfx_recordable", "broadcast: PFX scrapes" and
  "broadcast: PFX collisions", "broadcast: audio collisions", "mud", "scratches", "loose parts",
  "replay cam" and the vehicle and physics channels. So skid marks, particle effects and the
  collision sounds are replay channels of their own [D]; their record formats were not traced.
- The `mud` registration passes the dirt task's secondary interface (`task+4`;
  vtable `0x00D14F70`). Its frame write/read slots `+4/+8` return without
  serializing anything; its flashback apply slot `+0x1C` returns zero. This
  excludes a direct dirt sample in this channel. A copy through another
  channel or how the displayed dirt changes on seek still needs verifying.
- Sound: not recorded as such; the replay states switch the audio mode
  (`set_audio_paused_replay`/`PausedReplay`, `StateAudioStopReplayMusic`) and the post-race replay
  plays `audio/music/replay%i.WIM` [D]. Only collision sounds have a channel of their own
  ("broadcast: audio collisions") [D]. The replay's level and shuttle cues are §2.7.
- Camera: not recorded; the replay camera system chooses shots at playback (§2.5) [D].
- Highlight monitors (`OverCliffMonitor`, `LoseWheelMonitor`, `BodyWorkDamageMonitor`,
  `ObjectCollisionMonitor` with `MinDeltaSpeed`/`MaxDamage`… parameters) feed the replay
  director's event timeline [D strings], not the playback [I].

### 2.4 Playback control

The replay controller's mode (+0xA30) and shuttle (+0xA7C) [D]:

| Mode | Time step per frame (0x944430) |
|---|---|
| 0 recording/live | `+dt` |
| 1 play | `shuttle × dt` |
| 2 / 0xC paused | 0 |
| 3 reverse | `−dt` |
| 5 slow motion | `shuttle × dt × 0.1` |
| 6 slow reverse | `−0.1 × dt` |
| 8 / 9 frame step | `±1/60 s`, then pause |
| 0xB scrub (paused, key held) | `+0xA84 × shuttle × dt`, +0xA84 = 1.0 (0x943FF0) |

Input (0x944710, checked at the instruction level) [D]:

- When either the rewind or the fast-forward action is above 0.1:
  `f = (ff − 0.1)·1.111 − (rw − 0.1)·1.111`. The dead zone terms cancel, so `f = (ff − rw)/0.9`.
- Playing: the shuttle is `3f + 1` (f ≥ 0) or `3f − 1`, so a full key press runs at ±4.33×.
- Paused: a press scrubs (mode 0xB) with shuttle `f`; a release returns to pause.
- Released while playing: the shuttle returns to 1.
- Replay Pause toggles play/pause. Another action toggles slow motion (no keyboard binding).
  Frame step (modes 8/9) has no binding in the shipped presets either [D].

Keys [D] (preset 0 / pad preset 4):

| Action | Keyboard | Pad |
|---|---|---|
| Instant Replay (in race) | Return | Back |
| Replay Pause | F1 | A |
| Replay Rewind | F2 | left stick X left, D-pad left |
| Replay Fast Forward | F3 | left stick X right, D-pad right |
| Replay Previous / Next Lap | F4 / F5 | — |
| Replay Prev / Next Camera | F7 / F8 | LB / RB |
| Replay Jump In (Flashback) | F12 | X |
| Replay Save | S | X after a race (the original reads it nowhere; an extra, §3.4) |
| Start / end of the part to save | I / O (AUTHORED, §3.4) | D-pad up / down |
| Replay Exit | Escape | Y, Start |
| Slow motion, frame step back / forward | F6, comma / period (AUTHORED) | — |

### 2.5 Instant Replay and post-race replay flow

From `flow.bin` and `states.bin` [D]:

- **Instant Replay** (pause menu `instant_replay` link, or the Instant Replay action in the race:
  `c_in_instant_replay…`): `hide_pause_show_overlay` → fade out → `instant_replay_rewind`
  (`StateInstantReplayRewind`: back 10 s, clamped) → fade in → `instant_race_replay`
  (`StateInstantReplay terminal=false silent=false`), with the `instant_replay_interface` screen
  (`ScreenReplayInterface timeOut="6.0f" max_replay_markers="10" on_by_default="true"
  full_replay="false"`). Links: `BACK` → `instant_replay_end` → the pause menu; `loop` → fade → rewind again; `jump_in` → the Flashback states
  (`flashback_flash1..3`, `replay_jump_in`).
  - Times (F2099) [D]: both fades are `StateOverlayFadeOff` at normal speed, 1 s;
    `playOverlayOffImmediate` between them only takes the loading overlay away. The rewind's enter
    0x596C90 sets +0xA10, with which the step 0x941170 winds back 10 · dt per frame (without it: an
    eased 0.5 to 2.5 · dt), so ten seconds take one second and a shorter recording less. Its link
    0x57B500 leaves when the time is at the target (+0xA00) and its exit 0x57B3C0 clears the flag.
    The player is in mode 1 from the enter on (0x63E7C0), so the replay already runs while the
    picture clears. At the window's end the step 0x944430 pauses it (mode 2) through the fade out.
  - BACK leads through a fade and `instant_replay_end` to `c_pause_pause_copy_game_pps_final`: also
    a replay started in the race ends in the pause menu [O: flow.bin]. The port returns to the race
    (row 1009).
  - Port: `replay/opening.rs`. AUTHORED: the race stands still from the key press (the original's
    scheduler keeps the race state until the rewind [I]), and Replay Exit works in every phase;
    with less than a second recorded, on the grid, the request does nothing.
- **View Replay** (results pill) → `c_post_replay_interface` (`ScreenReplayInterface
  full_replay="true"`): `post_race_replay_stop` → `post_race_replay_begin` → fade in →
  `post_race_replay_play`; `loop` → fade → begin again; exit → back to the results.
- The interface buttons: pause/play toggle, rewind and fast forward (hold), exit (hold), save
  (hold), jump in (Flashback icon), camera left/right [D].
- The **terminal damage** replay (wreck menu link `terminal_damage_replay`): `osd_play_off` →
  `terminal_flash` → `terminal_fade` → `terminal_damage_delay` → `instant_race_replay_silent`
  (`terminal=true silent=true`) under `terminal_replay_interface`, with links BACK, `jump_in` and
  `terminal_damage_menu` [O: flow.bin]. Its cameras are the ones whose name starts with
  `TERMINAL` (0x93F770) [D]. `terminal_replay_interface` is a `ScreenReplayInterface` (timeOut
  6.0, `full_replay` false; states.txt:9430) [O]; `StateTerminalDamageReplay` (vtable 0xCDA57C,
  factory 0x5AB670, enter 0x57F530), the state that applies TerminalFX_02, backs the ids
  `terminal_damage_replay` and `terminal_damage_slowmo_replay`, which no flow node uses [O]. The
  shipped crash replay therefore shows Effect_0000, where `terminal_fade` left it. The terminal
  rewind variants (0x596C90: 0xE6DFF8 + 0.6 s + 2.0 s)
  are used by no flow node [O]; §6.
- **The final crash in slow motion** (`terminal_damage_slowmo_replay`, `slowmo="true"` at +0x2C; no
  flow node uses it) [D]:
  - Its rewind is `terminal_replay_rewind_forslow` [I: by its name]. 0x596C90 rewinds from now by the
    time of the wait at the wreck (0xE6DFF8), 2 s for the two picture transitions before it, and
    0.6 s (0xDB4FE8): to 0.6 s before the crash [I: if the transitions count race seconds].
  - The enter 0x57F530 sets the effect name TerminalFX_02, the replay camera and the director's
    TERMINAL flag, and mode 4 of the replay controller (mode 3 without `slowmo`). Both modes take
    the ordinary replay input (0x6BA130).
  - Each frame 0x57F770 sets the time scale (0x91CEE0, the player's shuttle) to 0.1 (0xDB4FF0) while the replay time is more than
    1 s (0xDB4FE0) before the end of the window, then to 1.
  - The link check 0x57F630 returns `terminal_damage_menu` (action 0x20), `jump_in` (0x1C, when a
    Flashback is allowed), `loop` at the end of the window (+0xA11), and `interact` when the controller has
    gone to mode 2, which pauses the player (0x9440F0(2)) and drops the effect. Who sets mode 2 was
    not traced.
  - The exit 0x57F5C0 clears the TERMINAL flag and moves the start of the window to 10 s before the crash.
  - TerminalFX_02 has the values of FlashbackFX_01 (FLASHBACK.md §2.5) [O].
  - Port: Slow Motion, the last button of the wreck menu (row 835), only with `[game] extra_content` on. `player::Player::crash`
    plays from 0.6 s before the crash at a tenth of the speed, the last second at full speed, and
    repeats. Its end is the moment when the wreck screen opened (`Player::until`): the original's rewind counts
    back from now, right after the wait at the wreck, while the port has the menu in between, and a race of one
    car is recorded on under it. After about two minutes there the crash is read from the spool file. In a race with opponents the
    cars drive on and are recorded until that screen opens, then the race ends ([F2201](../log/F2201.md)). Any playback control pauses it and gives the ordinary crash replay with its whole window;
    a change of camera does not (AUTHORED). `flashback::wreck_grade` draws the effect.

### 2.6 Replay cameras

The replay camera set is separate from the race cameras (F349):

- Per route, `replay_camera_config.xml` [D] (`grid_formats::replay_cameras`, verified on the four
  circuits):
  - zoom and static trackside cameras with position, orientation, FOV limits, a framing radius,
    `targetOffset`, `lookahead`, roll, shake and turn parameters;
  - spline paths (cubic Bézier chains, four points per segment) for cameras that move along the
    track;
  - activation zones (oriented boxes) whose `entry` handler activates one ordinary camera and one
    `TERMINAL_` camera; `target.replay_wing1` and similar name views of the car.

  | Route 0 | cameras | static | zones | initial camera |
  |---|---|---|---|---|
  | Donington | 76 | 2 | 27 | `Initial_Camera_R01` |
  | Nürburgring | 88 | 13 | 63 | `initial_camera` |
  | Istanbul Park | 86 | 15 | 59 | `Initial_Camera_R01` |
  | Long Beach | 86 | 7 | 36 | `initial_camera_01` |
- The car's `cameras.xml` has hidden replay views: wing1/2, rear1/2, roof1/2, driver1/2 and
  terminal (docs/CAMERA_VIEWS.md) [D]. The results screen uses `replay_roof2` for its "funky"
  camera (`StatePostRaceSetReplayCamera`) [D].
- The camera classes behind the parameters: docs/REPLAY_DIRECTOR_RESEARCH.md (zoom vtable 0xD001A8, static 0xD000D8).

### 2.7 Replay sound (F797) [D static unless marked]

Twelve functions read the replay controller's mode (world+0x2200, then +0xA30); the shuttle
speed S is at +0xA7C and a flag at +0x9FC. The two sound readers are called from the swoosh
manager's update 0x44E860 (docs/AUDIO_RESEARCH.md §7.4):

- **When they run [D].** 0x44E860 calls 0x442180, 0x442B30 and 0x4430C0 on every frame of a race,
  before the gate that keeps the swooshes silent (AUDIO_RESEARCH §52). So all of the following is
  heard in the original. Statically read; no recording of an original replay was compared.
- **The samples [D].** Bank 0x33 is `env_swooshzing`, and the cue numbers are its sample indices.
  They play on group 16 (HUD), the paused bed on group 15 (3DSpeech): group pointers start at
  [manager+0x28]+0x5AC. The PausedReplay mix takes every car, world, crowd and music group to
  −48 dB and leaves exactly these two at 0.
- **0x4430C0, the replay level.** Its target T is −48 dB while the replay is paused (mode 2) or in
  its opening rewind (+0x9FC), else 0, in every other mode and at any shuttle, also backwards
  (checked in the machine code; corrected 28 December 2026: this section had taken mode 0 for
  playing, but mode 0 is the live race, §2.4). The level +0x38C steps 4 dB per call toward T within
  [−48, 0] and goes to groups 0 to 7. In the live race with a shuttle below 0.97 it plays
  `rep_fast_post` (0x1D) and `rep_crash` (0x18); nothing was found that slows the live race.
- **0x4430C0, the loops.** One tape loop at −8 dB with a click at its start:

  | State | Loop | Click |
  |---|---|---|
  | playing, shuttle < 0; scrubbed back | `rep_rwd` (0x26) | `rep_rew_clk` (0x23) |
  | playing, shuttle > 1; scrubbed on | `rep_ffwd` (0x20) | `rep_ffwd_clk` (0x21) |
  | slow motion (mode 5) | `rep_slo_pre` (0x29) | none |
  | paused | none; the bed | none |

  A scrub sets the level to 20·log10(0.4875 + 0.125·|S|) dB and moves the pitch 4 % per frame toward
  0.5 + 0.625·|S|; a scrub that does not move the time (< 0.001 s per frame) is silent. The pitch
  starts at 0.5 after a pause and rises 0.05 per frame while playing. The bed is `rep_crsh_paws01`
  ten metres to the left and `rep_crsh_paws02` to the right, 9 m / 1000 m: it rises to −12 dB in
  half a second, falls while a scrub moves and in every other mode.
- **0x442B30, the other cues.** `rep_rewff_out` (0x25) when |S| falls to ≤ 0.2 from ≥ 0.9 and
  `rep_rewff_in` (0x24) the other way, both at −12 dB and not in a scrub. As the time passes the
  player's wreck (P+0xA18; from 0.2 s after to 0.067 s before) a boom, once until the replay turns
  back: `rep_fast_post` at the shuttle's pitch, or `rep_crash` in a scrub at up to half speed.
  `preempt_01b` (0x17) starts 4.13 · S before the wreck when S ≤ 0.1. Only the slow crash replay
  plays at such a speed (`StateTerminalDamageReplay` with `slowmo`, 0x57F770 sets S = 0.1; no node
  of the shipped flow uses it, row 835). In play mode with 0 < S < 1 the loop is `rep_slo_pre`
  (0x29) before the wreck and `rep_slo_post` (0x28) after it, at pitch 1 and −8 dB. `preempt_01b`
  lasts 4 s, so it ends just before the wreck; it plays at 0 dB and ends at a pause, in a scrub and
  above S = 0.1 (a float comparison, and 0x57F770 sets the same float, so it does play).
- **The opening rewind (F2099) [D].** An Instant Replay begins with a rewind on the black screen
  (§2.5). While its flag +0x9FC is set, two loops of `rep_rwd` sound: 0x442180's own on group 16
  at 0 dB and normal pitch, and the tape loop of 0x4430C0, which then takes the state for mode 3:
  −8 dB with the click `rep_rew_clk`, its pitch 0.5 at first and 0.025 more each frame up to 1.
  The cars are at −48 dB, the wreck's boom is armed again. When the flag falls the tape loop
  stops and 0x442180's loop goes on the fader list (0x41F460; step 0x43E620 → 0x433990): its
  gain falls evenly from 1 to 0 in 0.5 s.
- **What runs in a replay (row 348) [D].** The task scheduler 0x89E7A0 calls a task only when its
  mask has the current state's bit; 0x8684E0 sets the state: 2 in the race, 8 in a replay. The
  audio manager (game +0x21E4, vtable 0xCB7A38, frame 0x4549F0) is registered at order 0x19
  with mask 0x3F, so it runs in both. The physics sub-scheduler (game +0x1050, filled by
  0x632B10) has mask 2, so a replay solves no contacts.
- **The vehicle's own record (row 348) [D].** The "vehicle" recordable (game +0x220C, vtable
  0xD0FA88) writes 0x926E90 → 0x926A20 → 0x925ED0 and reads 0x946210 → 0x933130 → 0x930CF0. Its
  0xA4-byte record holds the pose, the engine speed (+0x1894), the linear and angular velocity
  and per wheel the steer, displacement, load, spin and contact material (+0xC0). Flags at
  record +0xA0 add blocks for the damage levels (0x91D4B0, read 0x91D620), the deformation and
  the inputs (0x91DE40, read 0x91DF40: throttle, brake, handbrake). Playback puts all of it back
  into the vehicle and its body (0xA69840, 0xA69860).
- **Car lamps in a replay (row 770) [D].** The inputs block is 4 bytes for every car: throttle (8
  bits), brake and handbrake (4 bits each), the gear byte +196C and two flags. 0x91DF40 writes the
  brake back to +E20 and the gear to +196C, which are what the lamp code 0x9024C0 reads (it is called
  from the scene update of a car, 0xA18460). Its fades take the absolute value of the time step, so
  they also run in a rewind. No main lamp request was found in the vehicle's record.
- So the per-car audio update 457BE0 finds in a replay what it reads in a race, except contacts:
  tumble, landing and the player's damage and suspension sounds play, the scrape stays silent.
- The mix mode around a replay is the flow's (AUDIO_RESEARCH §33): a replay from the pause menu
  or the results plays in Normal (0x429640 sets it when the replay plays; corrected 24 December 2026), the terminal-damage replay changes nothing [D].
- **The collision channel (F803).** The replay setup 0x64ECD0 makes it at +0x2234 through
  0x68A250: a subscriber of the "game broadcaster" for `BroadcastMessage_AudioCollsion`
  (0xCB0D38) with 50 slots of 0x30 bytes, vtable 0xCE9A88. Its write 0x68A580 copies each
  message into the frame; its read 0x694190, while playing with +0x9A9 set, re-dispatches the
  stored messages through 0x693080 to the same subscribers; 0x68A460 resets it. The messages
  are built by 0x42D580, called from the contact handlers 0x435B20 (at 0x435E59, 0x435E8F),
  0x43C320 (0x43C646, 0x43C672), 0x43CB70 (0x43CCC9, 0x43CCF3) and 0x43CD00 (0x43CE59,
  0x43CE83). 0x42D580 posts only when the audio manager's role is 0, the sound group is not 16
  and its counter +0x5B4C is below 15; the counter is never decremented, so at most 15 messages
  per race are recorded, none while Paused. The message holds the car (+4), the level in dB
  (+8, at least −42), the pitch (+0xC), the position (+0x10), the bank (+0x20), a Crashed flag
  (+0x24: the Crashed mix for 0.2 s) and the group (+0x28). The live handler 0x436300 plays a
  message only when the role is 1 and manager+0x5B80 is not 2.
- The role word is manager+0x24, stored by the manager's constructor 0x45D870 from its second
  argument; its only caller speech_new 0x466BA0 (at 0x466CCC) is called at 0x67A281 and
  0x67A297 with `[esi+0x21DC]+0x1C`, so the role is `[[x+0x21DC]+0x1C]+0x24`. Its writer was not
  traced, so whether recorded collisions are heard on playback in the original (role 1 then)
  is capture-only.
- Tyre sound and the gear whine have no recorded channel [D: none among the registered
  recordables]; with the car groups at full level in a playing replay they come from the
  replayed vehicles, which the audio manager keeps updating from [D].

## 3. The port

### 3.1 Recording (`replay.rs`, `replay/frame.rs`, `replay/stream.rs`)

- After every fixed tick (and after the damage parts' tick), `record` samples when the tick starts
  a new 1/30 s of simulation time: `floor(tick·12/25)` grows (a tick is 16 ms), i.e. 12 samples
  per 25 ticks [D 30 Hz; sampling on simulation time is AUTHORED, so recording does not depend on
  the frame rate].
- A snapshot holds, for every car (player first, then the opponents):
  - the pose as a full 3×4 matrix, so a sample decodes to exactly the recorded pose;
  - velocity;
  - each wheel's displacement, steering, angle and spin;
  - the wheel geometry (pivot, axis, wheel deformation frame);
  - the body deformation lattice (`body_deformation::Field::current`) and the
    four wheel fade bytes used for ground contact shading. Bit 0 of the inline
    deformation state is the active flag. Bit 1 adds a packed wheel word before
    the node count; old samples and intact wheels omit it and decode as white.
    A wheel-only change breaks the shared reference. Interpolation holds the
    earlier sample's rows with the lattice, including on a backward seek;
  - deflated and detached wheel flags, in bits 10–13 and 14–17 of the
    effects word. The replay restores both masks before selecting wheels
    for the reflected road plane. Older recordings decode as intact rather
    than inheriting the live car's punctures or missing wheels;
  - lost wheels' world frames;
  - whether the car brakes (+E20 > 0) and is in reverse gear (+196C == 9), one word (F1882).

  It also holds the contacts since the previous sample that start or feed an effect
  (`frame::Touch`: tick, car, both materials, point, normal, velocities, strengths), whatever their
  distance from the race's camera (F1882).

  For the dynamic props it holds the broken flags and every live piece's body pose.
- Encoding (AUTHORED layout, in the spirit of the original's tagged records): little-endian, one
  frame per sample. Wheel geometry, deformation and broken flags are written when they change,
  otherwise referenced by the number of the frame holding them. Each car's per-frame words
  (pose, velocities, wheel state, effect inputs) are predicted from the car's last three frames:
  linear (`2a − b`) when that predicted the previous frame's word better than repeating it, else
  a repeat; floats are compared in an order-preserving integer map. Only the residuals are
  written (zigzag, then varint), behind a 10-byte mask of the nonzero words; a car whose mask
  equals its last one writes a flag instead. A key frame (every word written as a residual from
  zero) starts every chunk and comes every `KEY_INTERVAL` = 64 frames, so a reader can start at
  any key frame; the decoder keeps the history and is reset on a cut. Measured on race.ini (12
  cars, tick 900): about 1.7 kB a frame (735466 bytes for 433 frames), 1.9 kB after a jump-in cut,
  against 4.09 kB raw. With what was added since, 2.5 to 3.0 kB (26 December 2026: twelve cars at
  Donington and in Detroit), so memory holds 40 to 49 s; the lamps take next to nothing, a contact about 40 bytes (F1882).
- Buffers [D sizes]:
  - the newest frames stay in memory up to 0x380000 bytes;
  - older 1 MiB chunks (AUTHORED size) go to a private spool, `<data dir>/replay-cache/replay.spool`,
    up to 0x7D000000 bytes, so the whole race stays available;
  - when the spool cannot be created, memory only: the oldest chunks are dropped (a ring), like
    the original without its cache;
  - a full spool stops recording.

  Restart Race clears the stream; the spool file is deleted when the app ends.
- Recording only reads the simulation. Holding the race for a replay is the pause menu's
  `Driving::paused`, so the race resumes bit for bit [V, §4].

### 3.2 Playback

- Instant Replay:
  - from the pause menu (it stays open underneath and shows again on Replay Exit), or with the
    Instant Replay key (Return, pad Back) in the race (Replay Exit returns to the race);
  - starts 10 s before the newest frame, clamped to the in-memory window [D];
  - loops back to that point at the end [D `loop`].
- View Replay (results) plays the whole recorded race from its first frame and loops to the start
  [D]. The screen darkens for 1 s before it and at its end ([F2101](../log/F2101.md)).
  The results art updates before replay hides the UI. The board and dim layer stay
  loaded but hidden until Replay Exit. `race_day_window_check.py --field series --rewind`
  checks both nodes after visibility propagation, including their return on exit.
  The terminal-damage replay plays by itself once the wrecked car has rested (round 5) and
  again from the wreck screen's Replay: from 10 s before the crash (not before the oldest frame)
  to the replay's start (§6), with the zones' TERMINAL cameras and the ordinary image; the wreck
  menu shows on its exit.
- A replay hides every root node of the interface except those with `StaysInReplay`: the scene's own
  picture when it is drawn at another size than the window's (`render_scale.rs`), and the touch
  controls, which have buttons of their own for a replay (ANDROID.md "Controls", row 980).
- Interpolation between two samples: translation lerp and rotation slerp for car bodies, lost
  wheels and prop pieces [D 0x92F9E0]. Wheel displacement and steering lerp; the wheel angle is the
  sample's angle plus spin × time, as the live presentation does. Deformation, wheel geometry and
  broken flags step with the earlier sample. A jump over 20 m (a reset onto the line) is not swept
  through (AUTHORED).
- Controls: [`player.rs`](../crates/grid-app/src/replay/player.rs) ports §2.4: play/pause, the
  ±4.33× shuttle, scrub while paused, clamping at the window's start. Next/Previous Lap jump to the
  player's lap starts (AUTHORED: next marker after now, previous more than 1 s before now). Slow
  motion (modes 5/6: play and its shuttle at 0.1×) and frame step (modes 8/9: ±1/60 s, then
  paused) are ported with AUTHORED keys F6 and comma/period (actions Replay Slow Motion, Replay
  Step Back, Replay Step Forward), since the shipped presets bind none. Replay Save (action id
  0x1F in the action table 0xE4DFA0, string 0xD01C40) is bound to S, but no code queries it: the
  input queries `push ID; call [vtable+0x2C]` exist for Jump In 0x1C (0x57B220, 0x57F630, 0x6DE370)
  and Exit 0x20 (0x57B220, 0x57F630), and a scan of the whole `.text` for `push 0x1F` before a call
  and of the replay code (0x570000–0x5A0000, 0x930000–0x950000, 0x6D0000–0x6F0000) for an
  immediate 0x1F found only unrelated sites (0x5BFF24, 0x942D7E). The interface draws a save (hold)
  button (§2.5), but its action is never read [I: unused on PC]. Nothing to port.
  Replay Jump In (F12, pad X) is Flashback, docs/FLASHBACK.md.
- The simulation is held for the replay. The live presentation still runs every frame, and the
  replay then overwrites it in `PostUpdate`:
  - car bodies and wheels; lost wheels at their recorded frames;
  - body dents, projected from the recorded lattice;
  - broken props and pieces;
  - the camera.

  Whatever else is placed on a car reads `replay::drawn_pose` (the replayed pose while a replay
  shows, else the live drawn one) after `replay::control`: the drivers seen from outside, the
  headlight beams, the cockpit mirror's camera, the upscaler's car motion. The paused race's own
  pose (`Driving::shown_pose`) is another time, metres away. Glass shards burst at the replayed
  car with its recorded velocity.

  Damage parts (F796): each frame records every car's parts off their rest place (a hinged
  part's swing angle, a detached part's world frame). The replay draws them as recorded at the
  replay time: a part still attached then is drawn at rest, a swinging one at its replayed
  angle on the replayed body, a detached one at its replayed world frame. Glass and lights are
  found again from the replayed deformation (not latched: a rewind restores them); shards fall
  each time the replayed glass breaks (no glass sound). When the replay ends the live
  parts, glass and lights return.
- Replayed effects ([`replay_effects.rs`](../crates/grid-app/src/replay_effects.rs)): skid marks,
  wheel debris and tyre smoke show the state they had in the race at the replay time, forwards,
  backwards, slowed and after a seek. The frame records each car's effect inputs (`Effects`:
  angular velocity, speed, mass, handbrake, rear coefficient, open-wheel flag, and per wheel the
  surface token, radius, width, load, excess force, rear term, spin, steer pair and handbrake bit;
  169 bytes a car, lerped between samples). Written raw they doubled a 12-car frame to 4.09 kB
  (a 30 s memory window); with the predicted residuals of 3.1 a frame is 1.7–1.9 kB, so the
  0x380000-byte memory window, and with it the Instant Replay rewind and the Flashback reach,
  holds about 65–72 s of a 12-car race, more than the 59 s estimated for the original's frame
  without effect channels; the original's window also holds its effect channels, its reach in
  seconds is not known [I]. The replay re-runs the race's own effect systems
  tick by tick from those inputs to the end of the tick it is in (the picture shows them at its own
  time, GROUND_EFFECTS_RESEARCH.md "Between two ticks"), starting at a checkpoint of their state: the race keeps one
  every 2 s (all of the last 20 s, older ones every 30 s), the replay adds one every 0.4 s it
  steps (48 at most), and the first recorded frame starts empty. Re-running is bounded to 6 ms a
  frame; a long seek catches up over a few frames. The live effect systems skip while a session
  exists (they are frozen anyway), and Replay Exit restores the race's effects exactly. This is
  equivalent to the original's channels (§2.3) for what is seen, without a stream per effect
  (AUTHORED mechanism). Reconstruction check: the replayed inputs equal the live ones bit for bit
  at every sample (§4).
- On Replay Exit the live view returns unchanged: drive_present redraws every part each frame, its
  deformation keys are cleared so live dents are projected again, and the HUD is shown again.
- HUD and menus are hidden while the replay plays (`osd_play_off`, `hide_pause_show_overlay`) [D].
  The replay panel (AUTHORED plain text) shows the title (the user's language strings), time,
  play state, camera and, for 6 s after the last input [D `timeOut`], the keys.
  Playback and the displayed speed share one rate. F6 scales playback and
  its shuttle to one tenth; paused scrubbing stays independent. Comma and
  period step by 1/60 s and pause, including in the Results replay.
- Engine sound (F797): every frame records each car's engine control (normalised engine
  speed, applied throttle, gear; `frame::Effects`). While a replay is shown, `engine_sound`
  sends the replayed controls to every car's engine voices once per frame and places them at
  the replayed poses and velocities (levels, pan, Doppler); the live controls return when the
  replay ends. The car groups get 0x4430C0's level (§2.7): −48 dB in a pause,
  else full, also in a rewind. The mix mode is Normal while the replay plays and PausedReplay in
  a pause, a scrub and slow motion. Backfires from the tick model stay silent in a
  replay; replay music is not played (§6).
- Tape sounds (`replay_sound`, `grid_tools::replay_audio`): the cues of §2.7. The bank is read when
  the first replay opens.
- Collision sound (F803): `collision_sound::tick` keeps every one-shot it plays (contacts,
  landings, the player's wheel displacement, glass) in `replay::PendingShots`, with the
  message's fields (car, variety, level, pitch, position, group) and a Crashed flag on the first
  one-shot of a call that set the Crashed mix; the next recorded frame takes them
  (`frame::Shot`). While a replay plays forward, `replay::control` collects the one-shots of the
  frames it crossed this frame (`Replay::shots_between`; none for a step over 60 ticks, a seek
  or a loop) and `collision_sound::replayed` plays them through the live gain path
  (`audio_mix::backend_gain`, the mode's group level, the distance curve, the pan), heard from
  the replayed player car for its own and from the camera for the others, with the replay level
  added; a Crashed one sets the Crashed mix. [I] deviations: the original records at most 15
  per race and only for role 0 (§2.7); the port records them all and plays them. The tumble
  loops and the player's damage and suspension sounds are regenerated from the recorded cars,
  whose player record holds the damage levels, brake and steering for it; the scrape stays
  silent, as in the original (row 348, §2.7).
- Car lamps (row 770, F1882): `lamp_signals::runtime::project` takes the brake and reversing lamps
  from the shown frame, between two samples in proportion (33 ms; the lamps' own fade takes 35 ms), so a
  pause, a rewind and slow motion need no state. The main lamps are lit as the replay's time of day
  asks (LE_MANS.md 3.4). A saved replay (section 3.4) does the same, though the race behind it never ran.
- Contact effects (row 761, F1882): `contact_sparks::replayed` runs the race's rules once for
  every tick the replay plays, on the recorded contacts near the replay's camera, and the rims of
  flat wheels from the recorded wheels. A step back, a jump of more than 60 ticks and the end of the
  replay clear them; fast forward plays the last 8 ticks of a frame. The systems that start are the
  race's, their particles are random.
- Tyre sound and gear whine (F803): the replay keeps a copy of each car's live vehicle and
  physical words taken when it starts (`ReplayedWords`) and writes the replayed state over it
  every frame: pose, velocity, mass, gear, time since the shift, drivetrain throttle, and per
  wheel the anchor, displacement, phase, surface token, radius, angular speed and load
  (`frame::Effects` records the shift time and the drivetrain throttle since F803). The rest
  the two models read (wheel radius `+F4`, the gear tables, the driven wheels, the fuel flag,
  the front mass fraction) does not change in a race. Once per replay tick crossed this frame
  (at most 8; a seek or a loop crosses none), replay-only tyre drivers (`tyre_sound::replayed`)
  and gear whines (`engine_sound::tick_replayed_whines`) run the live models on those words;
  their voices go to the live mixers, placed at the replayed wheels and car, with the replay
  level added. Paused or slowed, the last voices hold under the replay level's −48 dB. The live
  drivers start again when the replay ends [I: the original's tyre and whine state across a
  replay is not traced].

### 3.3 Cameras (`replay/director.rs`)

- Default: the **replay director**. Subroute 0 uses `replay_camera_config.xml` and subroute 1
  uses `replay_camera_config_1.xml`. For a two-leg event both are loaded before the race.
  The recorder selects by the player runtime's direction and clears zone history on a switch,
  including a restart from the second leg. If that direction's configuration cannot be read,
  the replay offers car views only (F1622).
  [O] All four Freestyle layouts share a looping opening rig. Its eye and aim
  both repeat in world space, even hundreds of metres from the selected start.
  [I] For paired time loops only, treat a zone occupied on the first recorded
  sample as an entry at that tick. The recorded entry works for Instant, Full
  and terminal replays. With no occupied zone the configured opening remains.
  Finite or player-driven paths still wait for an actual zone crossing.
  While recording, each crossing of a zone by the player's car (segment between two samples against the
  oriented box with `size` as half extents [I: the racing line passes 9–11 m below the zone
  centres on every circuit, so a full-size box would never be entered; see §4]) is logged with its
  tick. At any replay time the active
  camera is that of the last zone crossed at or before it (else the initial camera), so seeking
  and rewinding show the same shots as playing forward. Ordinary entries are used, and in a
  terminal-damage replay each zone's first `TERMINAL` entry (a zone without one keeps its ordinary
  camera [I]).
- Track cameras: the original's zoom and static camera classes, decoded in
  docs/REPLAY_DIRECTOR_RESEARCH.md (F441 audit). In short:
  - target = car matrix x `targetOffset`, or a point on `targetPath`;
  - eye = `Position`, or a point on `sourcePath`. Projection paths never go back and smooth by
    speed; time paths follow their percentage curve;
  - FOV = atan(radius/distance) within the limits, from `defaultFov` at `zoomPerSecond`, or fixed;
  - `turnEnabled` turns with angular dynamics;
  - static cameras never turn. Their stored orientation faces local +Z [I from
    activation zones and player poses]; Bevy faces −Z, so a half turn about
    local Y preserves the authored up direction. Zoom shots already compute
    a Bevy look direction from the target.

  The camera state is stepped at each replay sample from the activation and interpolated, as the
  original replays its recorded camera state. No shake.
- `target.NAME` entries use the car's own view NAME through the race camera code (F349).
- Next/Previous Camera cycle: director, then the car's `replay_*` views, then its race views
  (AUTHORED order). The original's cycle has no `replay_*` views: director, the car's non-hidden
  views, director (row 377; [CAMERA_VIEWS.md](CAMERA_VIEWS.md) §2).

### 3.4 Saved replays (`replay/file.rs`, `replay/scene.rs`, `replay/save.rs`, `replay/theatre.rs`)

An extra, only with `[game] extra_content = on`: the original draws a save button in every replay
bar and binds Replay Save to S, but nothing reads the action, and its "Replay Theatre" has texts
and no screen (docs/CUT_CONTENT.md 6.1). Format, folder and limits are AUTHORED.

- **Saving.** S (pad: X, whose Jump In does nothing there) while the whole-race replay plays after
  the race or the results show. The button strip of the results has a second button "Save replay"
  (pad X, Ctrl, mouse or touch), which then tells how it went with the original's texts. Its touch
  button stands under the results' own buttons, wherever they end (`menu_panel.rs` `touch_prompt`). The stream hands over its frames (`Stream::export`); a thread
  compresses and writes them, so the race flow goes on. Leaving the race waits for the thread. The
  next race may start recording at once: it takes another spool file while the old one is still read.
- **Where.** `<data dir>/replays/YYYY-MM-DD_HH-MM-SS_<track>.drigreplay` (UTC). The file is written
  as `.part` and renamed when complete. The folder holds at most 2 GiB; a full folder or disk refuses
  the save, and nothing is deleted by itself.
- **Format.** `DRIGRPLY`, a container version, then sections with a tag, a length and a CRC-32:
  `META` (JSON: date, version, length, place, time, scene), `SIDE` (JSON: lap starts, director zones,
  marshals' cues, the tick of GO, from which the time of day and the headlights of Le Mans are
  counted, and the crashes the stands react to), `INDX` (number of the first frame, then tick, chunk and length of every frame), one `CHNK` per chunk of the
  recording, deflated on its own, and `END `. A reader skips unknown tags. A file without `END ` or
  with a wrong checksum is reported as damaged.
- **Scene.** The settings keys that build the race again, with every choice written out: route and
  direction, discipline, laps, each car, livery, driver and name, the grid place, the team livery and
  the damage option. A field drawn by chance is saved as the cars that raced. A file can set only the
  keys in `scene::KEYS`; the viewer's picture, sound and control settings stay. When the scene is
  built, its cars are compared with the recorded ones.
- **Replay Theatre.** A row of that name on the Race Day page opens the list, newest first: track,
  date and time of day on the player's clock, and for the chosen race the car, place, time, length and size, and what the folder holds.
  Select plays, Button 3 deletes after a question. A file that cannot be played stays in the list
  with the reason. After the replay the list opens again. The page does not know who opened it, so an
  Extras menu (backlog row 809) can offer it too.
- **Clips** (`replay/clip.rs`). In the whole-race replay, after the race or of a saved file, I marks the
  start and O the end of a part (pad: D-pad up and down) and S (pad X; a phone has a button for each, row 980) saves the part as a replay file of
  its own, `..._clip.drigreplay`. A missing mark is the replay's own start or end; the shortest part is
  0.5 s. Without marks S saves the whole race. The frames of the part are decoded and encoded again as
  a recording of their own, because a frame refers to earlier ones; the same states come out. The file
  begins 10 to 30 s before the mark, back to where the replay camera was chosen: smoke, skid marks and
  the camera's movement in the first picture follow from them. They are computed under black and never shown.
  Skid marks older than that are missing. `META` says `clip` and holds the shown ticks. The list names a
  clip and its length, "(clip 0:11)"; a clip can be cut again.
- **Playing.** `--saved-replay FILE`. The race loads as usual but never runs: the full replay opens
  under black, once the scene can be drawn, and Replay Exit leaves the race. No start show, results,
  records or career.
- **What no file holds.** A live replay shows samples the race left of the wind on flags, trees and
  banners, of the camera flashes in the stands and of the smoke. A saved one runs these as it plays,
  with the recorded cars, and shows the same again after a rewind (`wind_history::History::motion`).
  Cloth near the replay's camera moves too, not only what stands before the player's car.
  So a flag waves differently from the race, and smoke is computed for the replay's camera: it thins
  with the distance from the camera, so near a trackside camera it is denser than what a live replay
  takes over from the race.
- **Old files.** The frames hold states, so changed physics or AI cannot change a saved race. What can
  break is the reading: `frame::VERSION` numbers the byte layout. A change to what `Encoder::encode`
  writes needs a new number, and the decoder has to go on reading the old ones. The test
  `a_file_of_version_1_still_plays` reads a file kept in the repository (synthetic cars). Version 2 adds
  the wobble of damaged wheels ([F2187](../log/F2187.md)) to frames that have one. A file of a
  newer version is refused with that reason.
- **Limits.** A Pro Touge replay holds the last leg only, as the live one does. Files are not promised
  to work in another version of DRIG than the one that wrote them or a later one. A mod car or mod
  livery that is gone cannot be shown.

## 4. Tests

- Unit:
  - `replay::frame`: encode/decode bit for bit with references and predicted residuals across
    key frames, the same-mask flag of a parked car, a reader starting only at a key frame (frames
    dropped before it), refusal of truncated frames, re-writing forgotten references,
    interpolation at and between samples, teleports;
  - `replay::stream`: the memory-only ring, spool round trip with out-of-order reads, a full
    spool;
  - `replay::race_tests::collision_shots_play_back_from_the_frames_crossed` (the shots of the
    frames after one tick up to another, oldest first, with their Crashed flag) and
    `replayed_words_feed_the_tyre_and_whine_models` (the replayed words give the tyre wheel
    positions and the whine's gear, shift time, throttle and driven wheel speed) (F803);
  - `replay::player`: the shuttle formula, pause/scrub, clamping, loop, laps, slow motion and
    slow reverse, frame step and its pause;
  - `replay::director`: zone crossing, the ordinary camera choice, zoom framing, path projection.
- Asset (`--include-ignored`):
  - `grid_formats::replay_cameras::shipped_route_0_directors`: the four circuits' camera
    configurations;
  - `replay::race_tests::recorded_frames_equal_the_live_race_on_*`: Donington,
    Nürburgring, Istanbul Park and Long Beach. Lacetti and BMW share the field, with 3 AI cars, and
    the AI drives the player's car, for 1600 ticks. Every recorded frame decodes to the live pose
    and velocity bit for bit, and the replayed body × wheel matrices equal the live
    presentation's. The effect inputs rebuilt from each frame (`wheel_ground::replayed`,
    `tyre_smoke::replayed_input`) equal the live `wheel_ground::sample` and `CarInput::read` bit
    for bit. The frame count is 12/25 of the ticks, memory stays within 0x380000 bytes,
    and the director's zones are crossed;
  - `replay::race_tests::instant_replay_leaves_the_race_bit_identical`: Donington, both cars,
    3 AI. Instant Replay from the pause menu at tick 900: 12 s of replay with fast forward, rewind
    and a camera change, a loop, Replay Exit back to the open menu, Continue. At tick 1200 the
    race digest equals a race that was never recorded or replayed. The in-race Instant Replay key
    returns to the race;
  - `replay::race_tests::replayed_drivers_sit_in_their_cars`: Donington, 4 cars, from tick 900:
    every driver stays within 1 mm of its car's body at the start, 40 % and 80 % of an Instant
    Replay and a View Replay, and in the live race before and after; driven in the bumper view, the
    player's driver is hidden live and shown whole in both replays;
  - `replay::race_tests::view_replay_plays_the_whole_race_from_the_results`: Nürburgring. Retire,
    View Replay from the first frame, laps, Replay Exit back to the results, the race unchanged.
- Interactive window: [`tools/replay_window_check.py`](../tools/replay_window_check.py) records a
  race with the autopilot in a 1280×800 window (tick interpolation on, no audio), plays the
  Instant Replay (optionally in slow motion, `replay_slow`), jumps in and races on to a second
  replay; PASS from the `drive_race_replay`, `drive_flashback` and `replay_effects` lines.
- Results: see the F entry in PROJECT_LOG.md.

## 5. Flashback

Ported on top of this replay system: docs/FLASHBACK.md. In short, the original restores every
recordable from the replay frame at or before the replay time and cuts the stream there
(0x93DDA0) [D]; the port reaches the same state exactly with full-simulation checkpoints, the
player's logged inputs and a re-run of the ticks up to that frame, then cuts the stream
(`Replay::cut`, `Stream::truncate`) and holds the session through the transition
(`Replay::freeze`, `Replay::finish`). The original's jump-in rules and the 10 s rewind constants
used by the flashback path (0xDB4FE4) are in FLASHBACK.md 2.

### Wind presentation in replay

The live solvers pause while the director shows an earlier lap. Previously
this also froze the picture: extending the recording changed the position
of a flag in a shot taken **before** the extension. The renderer now looks
up the state seen during the drive at the replay player's fractional tick.
The history is local to the scene and separate from the car stream. This
is a port design, not an identified record format in the original game.

- Foliage keeps wind time and nonzero spring displacements. The current
  camera still determines orientation and detail. CPU and GPU draws use
  the same leaf phase, evaluated from the interpolated time.
- Weighted scenery keeps the ripple direction, strength and phase. A phase
  that wraps through zero still advances forward between consecutive samples.
- Track flags keep the positions and shading normals last published to both
  sides. Parked flags share the last upload. The pending cloth step and its
  velocities stay paired with the live wind time. Exiting to a paused menu
  restores the live picture; driving resumes with the pending step.

The history samples at most once per 1/30 s interval. Foliage and ripples
keep 512 recent samples and up to 8,192 older ones thinned to eight ticks,
with an 8 MiB limit on variable payloads per history. Cloth keeps up to
8,192 samples, charging 32 MiB for frame references and new panels. At
the eviction boundary one older shared pose per actor can remain in use.
Before the retained window the renderer shows rest. Flashback cuts the
discarded future on resumption, keeping the live solver and using the
returned focus for cloth visibility. A race restart clears the histories.

## 6. Open items

- The highlight monitors'
  structure is traced (REPLAY_DIRECTOR_RESEARCH.md §2.7) but not their parameter data; the
  terminal-damage replay's start position needs a capture (below).
- Replay sound (§2.7): engine sound (F797), tyre sound, the gear whine and collision sound
  (F803), the tumble loops and the player's damage sounds (row 348) are replayed; the tape
  sounds and the opening rewind are played; replay music is not. Capture-only: whether the role is 1 on playback (recorded collisions
  audible), how the cap of 15 recorded messages shows in a long race, and whether a replayed
  Crashed message sets the Crashed mix.
- Tyre smoke, skid marks and wheel debris are replayed (`replay_effects.rs`), since F796 damage
  parts, glass, lights and shards, since F1882 the car lamps and the contact effects.
- Replay Save has no consumer in the PC executable (§3.2); the port saves replays as an extra (§3.4).
- Terminal-damage replay (round 3, corrected in round 4): the wreck screen's Replay runs a
  terminal session (`Replay::request_terminal`): the director takes each zone's first `TERMINAL`
  camera (0x93F770 compares 8 characters; 0x93F840 passes both to 0x93C9D0, which shows it while
  the director's +0xD20 flag is set [I]) and keeps the ordinary one where a zone has none [I].
  Round 3 also graded it with TerminalFX_02, read as the enter 0x57F530 of
  `terminal_replay_interface`; 0x57F530 belongs to `StateTerminalDamageReplay`, which no flow node
  uses (§2.5), so round 4 removed the grade.
- TERMINAL flag lifetime (round 5) [D]: +0xD20 (director ctx+0x2254 → +0x14) is set to 1 by
  `StateTerminalDamageDelay`'s update 0x57F1A0 when the wrecked car rests (before its 1 s count),
  by the delay's link 0x58E2E0 for a `FinalBoundary` disqualification, by 0x57F530 (unused state)
  and by the terminal rewind; it is cleared only by `StateInstantReplayRewind`'s enter (non-terminal)
  and its exit (terminal). The silent replay's enter 0x596A40 (its arguments read by 0x57B1B0:
  +0x2C terminal, +0x2D silent) and exit 0x57B180 (which sets +0x28 |= 0x100 and restores force
  feedback through 0x7EB110(+0x2E)) leave it, so the crash
  replay that follows the delay shows the TERMINAL cameras. 0x607BC0 also reads +0xD20 with the
  camera's +0x42, for the shadow cascade set-up only. The port turns the TERMINAL choice on with
  the terminal session; between the rest moment and the replay no replay camera is shown, so the
  difference is not visible.
- Terminal window (round 4) [D]: the silent StateInstantReplay enter 0x596A40 zeroes the rewind
  (P+0xA20, the engine's rewind amount at engine+0xA10 with the engine at P+0x10; F1416)
  and posts UpdateMessage_ReplayState; its handler 0x63EBC0 sets the window END to the replay's
  start Te (0x91CA80, amount 0) and START to max(W − 10 s [0xDB4FE4], oldest frame) (0x91CC00),
  where W is the crash time stored at P+0xA18 by 0x59D870, and saves W − 10, Te and W in
  0xE6E008/0xE6E010/0xE6E018. It plays (0x9440F0(1)) then pauses (0x9440F0(2)) the player, which
  sits at END; forward stops at END and rewind at START. The terminal link 0x57B220 sets the
  replay controller's mode 3 (0x6A14D0); 0x1C leads to `jump_in`, 0x20 to `terminal_damage_menu`.
  Round 5: nothing automatic moves the time from END back to START [I: static]. The replay
  controller (ctx+0x225C; constructor 0x6A1430, vtable 0xCEC3E0, update 0x6BA130) in modes 3/4
  runs 0x6B6250, the terminal-intro tutorial, then the ordinary input 0x6AEF30, which moves time
  only on the player's rewind/play/shuttle; the player step 0x944430 → 0x944220 and the reverse
  step 0x9407A0 stop at the window's ends. The menu's Replay re-enters the replay through
  `loop_entry_special` (0xCCBF40, set by 0x524210), which keeps the saved window and crash time
  (0xE6E008, 0xE6E010, 0xE6E018). Whether the ScreenReplayInterface itself issues a rewind or play
  on entry needs a capture; its `timeOut` 6.0 is the key-hint fade (§3.2). The port anchors the
  window at the tick the player's car took terminal damage (`PostRace::wreck_tick`) and plays
  from START (AUTHORED start position); a terminal request without a crash time (the `replay_terminal` diagnostic) keeps the last 10 s.
  End of the window (F1408, row 95): none of the six `*_terminal_damage_loop` nodes
  (`c_`, `t_`, `f_` × `in`, `pause`) has a `loop` link, while every ordinary `instant_race_replay`
  node and `post_race_replay_play` has one [O: flow.bin]. The port's player looped every window,
  so the crash replayed every few seconds with its sounds and the Crashed mix behind the wreck
  screen (the owner's "sound loops after a wreck"). The terminal session's player
  (`Player::loops` false) now stops at END and pauses there (`Event::End`), as 0x944220 does
  [D]; the shared replay level then falls to its paused floor (0x4430C0, −48 dB). The rewind and
  play controls still work from END.
  The terminal rewind variants of `StateInstantReplayRewind` (`terminal_replay_rewind_forslow`,
  `_visual`, `_special`; enter 0x596C90 rewinds by 0xE6DFF8 + 0.6 s (0xDB4FE8) or 10 s + 2.0 s, or
  by the whole elapsed time) are used by no `flow.bin` node [O]; 0xE6DFF8 is read only there.
- The shipped flow plays the crash replay by itself after `terminal_damage_delay` and shows the
  wreck menu on its exit; the port does the same since round 5 (`PostRace::crash_replay`; an
  unattended scripted run with diagnostics `results_continue` skips it). Where the original's
  crash replay starts (paused at END, or played from START) needs a capture; the port plays from
  START (AUTHORED).
