# In-race pause menu

17 October 2026, Claude Code. The original's in-race menu in the playable app
(`crates/grid-app/src/pause_menu.rs`). Static research only: no live process, no input sent to
the original.

Markers: **[D]** read directly from shipped data, **[V]** verified by a test or run, **[I]**
interpretation, **AUTHORED** the port's own choice.

## 1. Evidence

Private evidence in the main checkout: `local/pause-menu/` (`states.xml` and `flow.xml` decoded
with `tools/validate_binxml.py`'s decoder, string scans made with `tools/scan_strings.py`).

- The menus are not in the front-end `.pssg` databases. `fePersistentDatabase.pssg` has only the
  generic `in_game_N_button` glyphs and `pause_root` [D].
- The screens are defined in **`system/states.bin`** (GRID binary XML). Classes include
  `ScreenPauseMainMenu`, `ScreenPauseBase`, `ScreenPauseOptionsSound`, `ScreenOptionsBasePause`,
  `ScreenOptionsAdvancedControlsPause` and `ScreenYesNo`. Each screen has an `itemflow` (order), items with
  `IBSelectableSimple link=…` and `IBTextStatic string=…`, and an `overlay` of button help [D].
- **`system/flow.bin`** is the state graph. It says which screen each event type uses and where each
  link goes [D].
- Labels are language ids in `language/language_*.lng` [D]. `grid_formats::language` reads that
  table: big-endian `LNGT`, then `HSHS`/`HSHT`, then `SIDA` (count, then id/text offset pairs), then
  the `SIDB`/`LNGB` blobs. The app shows the user's own English texts at run time.
- Menu input: `ActionMap/actionMapPreset0.xml` (keyboard) and `actionMapPreset4.xml` (XInput) have
  a `<!-- Menu Actions -->` block. `repeatSettings.xml` gives the held-direction repeat: delay
  0.35 s, then every 0.15 s [D].

## 2. Which menu

`flow.bin` has one pause branch per front-end flow. Each picks its main menu through
`current_event_type_decision` [D]:

| Flow | Main menu | Buttons (itemflow order) |
|---|---|---|
| `f_` Race Day free race | `pause_mainmenu_free_race` | Continue, Instant Replay, Restart Race, Options, Retire from Race |
| `t_` test drive | `pause_mainmenu_test_drive` | Continue, Instant Replay, Restart Test Drive, Options, Finish Test Drive, Ghost Car |
| `c_` career race | `pause_mainmenu_career_race` | Continue, Instant Replay, Restart Race, Options, Retire, Quit to Garage, Sponsor Objectives |
| intro / driver offers | `pause_mainmenu_intro_race`, `_driver_offers` | as career, without Sponsor Objectives |

Timed events outside Career (races with or without opponents) use **free race**.
Free practice has no closer original event than the **test drive** [I].
Career races of the player's own team have all seven actions, driver offers the first six.
**Quit to Garage**
uses `exit_race_confirm` (default Yes); No or Back keeps the race paused, and Yes
returns to Main without collecting the current round. GRID World then offers Resume.
[O] This route was observed between the two rounds of Bay Bridge Trophy, including
Resume after restarting the game: [front-end flow](FRONT_END_FLOW.md).
The asset test
`menus_match_the_original_states_file` compares links, strings and order with `states.bin` [V].

All main menus have the same overlay [D]: select `default_buttontext_select`, back
`pause_return_to_race` ("Back"), button3 `pause_reset_to_track` ("Reset Vehicle").

Links in the free-race flow [D]:

- `BACK` (Continue, or the back button): blur off, OSD on, back to the race.
- `restart` → `restart_race_confirm` → `restart_darken` → `restart_overlay_hide` → `closed_shutters_restart` (`StateRestartRace`).
- `retire_race` → `retire_race_confirm` → `post_race_retire_race_entry`, i.e. the post-race screens.
- `settings` → `st_pause_options_entry` → `pause_settings_standard`, `_wheel_no_ffb` or `_ffb`, by controller.
- `reset_car` (button3) → `reset_car_confirm` → fade → `reset_car` (`StateIngameResetToTrack`).
- `instant_replay` → the instant replay: 10 s back (0xDB4FEC), see docs/REPLAY.md. An earlier
  version of this page said 15 s without a source.

Confirmations are `ScreenYesNo`: No (`overlay_popup_generic_decline`), then Yes
(`overlay_popup_generic_accept`). `active_default="0.library.button_1"`, so **Yes is the default**
[D].

Options screens [D]:

| Screen | Rows |
|---|---|
| `pause_settings_standard` (pad, keyboard) | Sound Setup, Screen Setup |
| `pause_settings_wheel_no_ffb` | Sound Setup, Screen Setup, Advanced |
| `pause_settings_ffb` | Sound Setup, Screen Setup, Force Feedback, Advanced |
| Sound (`*_pause_st_sound_optionsscreen`) | Effects Volume, Speech Volume, Music Volume (sliders, %); button3 Undo |
| Screen Setup (`*_pause_st_osd_optionsscreen`) | Lap & Times, Race Position, Mini Map, Dials (on/off), Speed Unit (km/h, mph) |
| Advanced (`*_pause_st_adv_optionsscreen`) | Steering Deadzone, Steering Saturation, Steering Linearity, Acceleration Pedal Deadzone/Saturation, Brake Pedal Deadzone/Saturation, 900 degree wheel |

Leaving a settings screen autosaves the profile (`*_st_*_autosave`) [D].

## 3. The port

- **Pause** (keyboard Escape or P, pad Start) opens the main menu.
  - Keyboard Escape is the original preset 0's Pause key. P is kept from the prototype. Escape no
    longer closes the app.
  - While the menu is open, `Driving::paused` holds every fixed tick. Nothing in the simulation,
    AI or race manager runs. The engine and tyre sound are muted, as they already were on pause.
- **Navigation:**
  - keyboard: arrows or numpad 8/2/4/6, Enter, Escape (back), Ctrl (button3);
  - pad: D-pad or left stick, A, B, X (button3);
  - held directions repeat after 0.35 s, then every 0.15 s;
  - lists wrap (`wrapV="true"`); left/right toggle combo boxes, which wrap too.
- **Continue / Back** resumes. The race continues exactly where it stopped [V].
- **Restart Race / Restart Test Drive**: Yes first darkens the screen for 0.1 s with the menu
  still up (`restart_darken`, below); then the whole event restarts, the same as `R`. That
  covers:
  - every car (state, damage, deformation, lost wheels);
  - the shared world and its dynamic props;
  - the AI drivers, the race manager (catch-up, choreographer) and the standings;
  - lap timing and the countdown.

  The restarted race replays a fresh race bit for bit [V].
- **Retire from Race**: after Yes, the player is retired (`Out::Retired`), the race is classified
  and `drive_race_result` lines are logged. Then the original's results screen follows
  (docs/RACE_HUD.md). Only its Continue and Exit leave the event, which closes the app.
  - F348 closed the app here directly, a stopgap until the results screens existed. The F348 entry
    in PROJECT_LOG.md keeps that history.
- **Finish Test Drive**: after Yes, the app closes (practice).
- **Reset Vehicle** (button3, with its confirmation): starts the player's reset job, the same one
  the auto trigger starts (`PlayerReset::request`, `c_pause_reset_car` [I]): a 1 s fade, the car
  placed at rest on the route's progress line at the middle of it, no car-to-car contact until 5 s
  later and no other car overlaps (docs/RESET_AND_RESPAWN_RESEARCH.md 3.2 and 6). It is offered
  only when the route has a reset line; a request while a job runs is refused.
- **Options**: the standard screen, or the wheel screen for `device=wheel`. There is no force
  feedback in the prototype, so the `_ffb` screen is not used.
  - Effects Volume trims the engine and tyre groups in dB like the original (4124A0:
    -24·(1-v), silent below 10 %; F422, docs/AUDIO_RESEARCH.md).
  - Lap & Times, Race Position, Mini Map and Dials hide those HUD groups (docs/RACE_HUD.md). Speed
    Unit switches the HUD between km/h and mph.
  - Advanced recalibrates every steering, accelerate and brake binding live
    (`ActionMap::calibrate`, the same as `[input] *_deadzone`/`*_saturation`). The dead zone stays
    below the saturation.
  - Changes apply at once. Button3 (Undo) restores the values the screen was entered with.
  - Starting values come from `[sound] effects` and `[osd] lap_timer`/`position`/`minimap`/`dials`/`speed_units`
    (docs/SETTINGS.md) and from the live input calibration.
- **Sponsor Objectives** (career races of the own team): the sponsors on the car in slot order, the
  major one first, each with its kind, its objective and its money per race. Back returns to the menu.
  - [D] The original's `pause_sponsor_objectives` (`ScreenPauseSponsorObjectives`, fill 0x54CFA0)
    lists only occupied slots (0x4CB690). `header` is the sponsor's name (0x4CB350), `subheader`
    `pause_sponsor_objectives_major` or `_minor`, `discipline` "objective: money" from
    `sponsor_objective_type.type_string_id` with `[POSITION]` = `objective_details` (0x4D2B70) and
    `money_reward` (0x4E1F80). The money is the plain reward, although the major sponsor pays double.
  - The original scrolls the list; the port's panel holds all eight slots. No code was found that
    hides the button without sponsors, so the page can be empty.
- **Instant Replay** (F360, docs/REPLAY.md): the last 10 s with the replay controls and cameras;
  the menu stays open underneath and shows again on Replay Exit.
- **Steering Linearity** (Advanced, F481) is a slider of 20 steps (5 %), matching the option's
  integer slider `wheelLinearity` /20 [D]. The default is 70 % = 14/20 [D]. It sets the wheel
  response `(L − 0.5)·2` of the 828670 command shaping (`assists::wheel_command`, [D],
  docs/DRIVING_ASSISTS_RESEARCH.md §2.5) at once: `Runtime::assists.wheel_response` is read every
  tick, and replays are snapshots, so the change cannot desync them. Only `device=wheel` steering
  is shaped. It is saved as `[assists] linearity=` with the Advanced screen; at launch it is read
  back from the aids.
- **Speech and Music Volume** (F481) are 10 % sliders like Effects, saved as `[sound] speech` and
  `music`. The original trims the speech groups 14, 15, 19 and the music groups 10, 18 with the
  same dB law (4124A0/411DE0 [O], docs/AUDIO_RESEARCH.md). The port plays no speech or music yet,
  so for now the values are only kept.
- **Shown but not selectable** (dimmed), because the prototype has no counterpart yet:
  - Ghost Car (a test-drive feature of its own);
  - 900 degree wheel: what it changes was not traced. A search of the decoded front-end strings
    found only the menu entry, not its effect.
- **Gear safety:** pad A is both Menu Select and Gear Up. Every menu action clears the gear queue,
  so a menu press never shifts the car.
- **Pad stick Y:** the original flips XInput Y thumbs (1 − v) when its device flag +0x94 is set
  [D], and binds Menu Up and Look Up to `biDirectionalLower` [D]. So the port now reads both Y
  thumbs flipped (stick up reads low), which makes Menu Up go up [I]. Look Up/Down has no consumer
  in the app yet.
- **Log lines:**
  - `drive_menu version=1 … action=open|resume|restart|reset-car|retire-race|finish-test-drive`;
  - `drive_menu version=1 action=apply …` and `action=unavailable button=…`;
  - `drive_menu_reset version=2 accepted=…` and the job's `drive_reset version=2 event=start|place|end|disqualified …`;
  - the existing `drive_sample event=pause|resume|reset|retire`.

AUTHORED presentation:

- a centred panel in the look of the settings pages (docs/SETTINGS.md): title, subtitle
  (confirmations), dark bars with the selected one yellow, unavailable rows dimmed, and the prompts
  with button pictures;
- slider steps of 10 % (volume) and 5 % (controls);
- none of the original's animated glyphs, paused-world camera or audio ducking.

**The pause art (2026-11-10; bloom ported in F784).** What the original shows behind the
menu is a post-process change, not a picture:

- Entering pause, `flow.bin` runs `pause_copy_game_pps_final` (`StateCopyPostProcessEffect`: copies
  the race's current `Effect_0000` Bloom, ToneMap, ToneMapFast, BloomFromDsX4, FinalMix,
  ColourBalance and FEPausePostProcess groups into `fepause_final`), hides the OSD, then
  `pause_increase_blur` (`StateWayPoint`: to `fepause_final` in 0.3 s). Back to the race runs
  `pause_decrease_blur` (to `Effect_0000` in 0.29 s); Restart's Yes runs `restart_darken` (to
  `fepause_restart` in 0.1 s) [D, `states.bin`, `flow.bin`].
- `fepause_final` in `postprocess/effects.xml` (chain Type2): ToneMapFast lumMin 0.25, lumMax
  0.28, adaptMax 0.05; MotionBlur blurLength 0; vignetteAmount 0.9, scale (1.06, 1.00), shape 0.7,
  colour black [D]. `frontend/persistentdatarender.xml` overrides it per case
  (`pause_post_process`: lumMin 0.2, lumMax 0.6, adaptMax 0.5, bloomAmount 0.4; `_no_tonemap` and
  `_ultra_dark` variants), and `restart_post_process` sets `fepause_restart` contrast 0.15 [D].
  Its comment says the pause effect keeps its own MotionBlur and DOF values but takes the game's
  current Bloom, ToneMap, FinalMix and ColourBalance [D].
- The menu glyphs (`in_game_N_button`, `pause_root`) live in `fePersistentDatabase.pssg` [D].

What this leaves on screen: the OSD goes (DRIG's HUD already hides while the menu is open,
`race_hud.rs`); the race's own Bloom, ToneMap, FinalMix and ColourBalance stay (the copy), so
`fepause_final`'s own vignette is replaced by the race's; MotionBlur goes to 0 (nothing moves while
paused); `type2.xml` has no depth-of-field pass, so "blur" in the state names is not a blur of
the picture [D]. What changes is the override: `bloomAmount` 0.4 over the race's 1.0 and
ToneMapFast's adaptation range. Which of the three `pause_post_process` variants a race uses was
not traced; the plain one is taken [I].

Port (F784, `pause_menu::pause_bloom`): the race camera's bloom intensity times
1 − 0.6 × share, share going 0 → 1 in 0.3 s when the menu opens and back in 0.29 s when it closes
(by real time, linear [I]).

The ToneMapFast override (2026-11-10) stays open, blocked on backlog row 77. In the original,
lumMin, lumMax and adaptMax only clamp and pace the FastLumAdapt adapted luminance (`type4.xml`:
FastLuminanceFromX4, FastLumAdapt). That luminance feeds the softening `inExposure`, the motion
blur `lum_in` and the no-blur merge's exposure. The ordinary Type2 merge (`CheapFinalMerge`) has
no exposure term: its disassembly ends in `C·contrast + brightness`, clamped to `maxbrightness`
[D]. DRIG has a fixed exposure (`graphics.rs` `Exposure`) and no adapted luminance, so there is
nothing for the override to act on until row 77 ports the original's merge.

Restart darkening (2026-11-10, `pause_menu.rs` `RESTART_DARKEN`, `restart_veil`):

- [D] `restart_darken` is a `StateWayPoint` to `fepause_restart` in 0.1 s. `fepause_restart` exists
  only in `persistentdatarender.xml` `restart_post_process`: chain Type5, the same id 17 as
  `fepause_final`, ColourBalance contrast 0.15 (`effects.xml` gives `fepause_final` contrast
  1.0). The flow then hides the overlay and closes the shutters on `StateRestartRace`.
- Port: Yes keeps the menu open and the race paused for 0.1 s of real time; the menu takes no
  input meanwhile. Then it closes and the race restarts in the same frame, so the restarted race is
  still bit-identical to a fresh one.
- [I] The race's contrast is taken as 1 and the waypoint as linear in real time. DRIG has no
  ColourBalance pass, so a black UI veil under the menu panel (`GlobalZIndex` 9, the panel is 10)
  stands in for it. UI blending is in linear light, so the veil's alpha is 1 − k^2.2 with
  k = 1 + (0.15 − 1) × share: the sRGB picture is scaled by k, ending at 0.15 of its value.
- The results screen's Restart Race is a different flow (`overlay_fade_on_hh`) and is unchanged.

**Autosave (F480).** The original saves the profile whenever a settings screen is left: every
`*_st_*_optionsscreen` has a link to an `*_st_*_autosave` state [D]. The port does the same.
Leaving Sound Setup, Screen Setup or Advanced (Back) returns `Command::Save`, and the app writes
the options to `<data dir>/settings.ini` (`settings::save_options`), the same file the Driver Aids
and PC Settings pages use:
- `[sound] effects`;
- `[osd] lap_timer / position / minimap / dials / speed_units`;
- after Advanced only, the six `[input]` `*_deadzone` / `*_saturation` items.

Other keys and comments are kept. Earlier tune items are removed from the `[input]` lines, so
`device=wheel` stays. The written file is read back and compared before it replaces the old one.
The next launch starts the menu and the HUD from these values. A `--settings` profile that sets the
same keys still wins, as for every key (docs/SETTINGS.md). The launchers' profiles set none of them.
`PauseMenu::save_to` is `None` outside the app, so tests never write a settings file. Log:
`drive_menu version=1 action=save tunes=… path=…` or `action=save_failed`. Not ported: the
original's profile file and its write timing within the autosave state (only the trigger is
reproduced).

## 4. Tests

- `pause_menu::tests` (unit) cover:
  - order and links;
  - wrap;
  - Escape as Pause plus Back counting as one step;
  - No/Yes and the default answer;
  - unavailable entries;
  - Reset Vehicle with and without a line;
  - options limits and Undo;
  - the repeat timing.
- `pause_menu::tests::menus_match_the_original_states_file` (asset) compares, against `states.bin`:
  - both main menus;
  - both options screens;
  - the sound, screen and advanced rows of the `f_` and `t_` flows;
  - the four confirmations.

  It also checks that every label exists in `language_eng.lng`.
- `pause_menu::race_tests` (asset and private CD01/BP01/DF01; 3 AI opponents, 2 laps, keyboard
  through the input layer):
  - `pause_menu_freezes_the_race_and_resumes_bit_identically`:
    - drive to tick 300 and open the menu;
    - browse Options › Sound, change and undo the volume, and idle for 50 frames;
    - back out and Continue, then drive to tick 600.
    - The state is unchanged during the pause, and at tick 600 it equals an unpaused run. The
      state digest is the FNV over every car's vehicle and physical words, plus lap, event clock,
      standings, props, contacts, retirements, race-manager log and AI throttles.
  - `restart_race_resets_cars_damage_ai_timing_and_props`:
    - drive 1800 ticks into the field and the barriers, then Restart Race from the menu (Yes by
      default);
    - during the 0.1 s darkening the race stays paused at segment 0 with the menu open;
    - the state after the restart frame equals a fresh race after one frame;
    - the restarted race driven 900 ticks equals a fresh race given the same input [V].
    - The first attempt left real damage behind: player damage words changed and 115 car-contact
      ticks. It broke no prop.
- `source_vehicle::multi::tests::reset_restores_intact_props_and_replays_a_fresh_world`
  (grid-tools, asset and private):
  - break two tyre stacks and drive 200 ticks, then reset;
  - no events or pieces remain, the body count and the world/vehicle hash are back to the start;
  - 200 more ticks equal a fresh world [V].
- `language::tests` (grid-formats): synthetic tables and the shipped English table.
- `settings::tests::pause_menu_sound_and_screen_options`.
