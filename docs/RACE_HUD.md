# In-race HUD and post-race results

17 October 2026, Claude Code. The original's race HUD layout and its post-race screens in the playable
app. Code: `crates/grid-app/src/race_hud.rs`, `crates/grid-app/src/post_race.rs` and per-car lap times
in `grid_tools::race::Standings`. Builds on the pause menu (docs/PAUSE_MENU.md). Static research only:
nothing was attached to the original and no input was sent to it.

Markers: **[D]** read directly from shipped data or code, **[V]** verified by a test or run, **[I]**
interpretation, **AUTHORED** the port's own choice.

Private evidence is in the main checkout under `local/pause-menu/` (`states.xml`, `flow.xml`) and
`local/hud-results/` (`scripts/cstr.py`, `runs/`).

## 1. HUD: what the original has

`Osd/sceneconfig.xml` is the HUD's node tree [D]. The groups are below, in tree order.

**`osd_right`**
- `object/dial_main=dial`:
  - `redzone`;
  - `object/dial_damage=damage` (engine, gears, suspension, steering, wheel 1–4: the F333 icons);
  - `object/dial_pressure=accelerate` and `=brake` gauges;
  - `object/dial_speedo=speedo` (three digit glyphs) and `object/dial_odo=odo` (seven digits);
  - `gear`, `outer_face`, `light_gear`, `light_revs`, `mph_kmh`;
  - the rpm `needle` with two blur images.
- `object/boost=boost`.
- `object/position_main=position`:
  - a stacker of four name pills, player1 on top (y 238.6, then 24 lower each [V]; `player1..4`, each with name, position and split time);
  - `position_group` with `pos_number / pos_total`.

**`osd_left`**
- `object/messagebox=counter`: the central message box and its segmented timer.
- `object/minimap_main=minimap`: `track_mask` (`rd4minimap`), `brake_light`, `object/flag=flag`.
- `object/lap_time=lap_time`, the stacker `lap_time_stacker` (rest y in dial2 [V]) of:
  - `main_group` (0): `big_lap_number / big_lap_total`;
  - `race_group` (-48.18): race time;
  - `lap_group` (-73.18): lap time, plus the `pb_wr` lap-record animation;
  - `best_group` (-98.18): best time;
  - `offers_group` (-129.054).
  The groups have no animation of their own; each slot has `{slot}_title` and `{slot}_time`.
- `object/points_main` (drift only).

**`osd_bottom`**
- the drift meter.

**`osd_top`**
- `object/wrong_way_pill`;
- `object/penalty_pill`;
- drift combo.

Above the cars there are seven `driver_id` name tags.

`Osd/config.xml` [D]:
- Four selectable groups: `dial`, `minimap`, `raceposition`, `lapinfo`. These are the pause menu's
  Screen Setup toggles.
- Layouts: `race` shows all four; `spectatormode` shows only `lapinfo`.
- `dialinterface`:
  - `revlimit` 0.95, `gearchange` 0.90, `smoothing` 1.0;
  - display ranges 12000, 10000 and 8000 rpm, each with a 2000 rpm `redline`.
- `playerspositioninterface splitdisplay maxduration="10.0" minduration="5.0"`.
- `minimapinterface`:
  - `excessivespeedindicator threshold="10.0" lookahead="2.0" …` (the brake light);
  - `wrongway wrongwayinterval="4.0" rightwayinterval="2.0"`.

HUD texts in `language_eng.lng` [D]: `osd_lap` LAP, `osd_race` Race, `osd_time` TIME (the race
and remaining time rows), `osd_laptime` LAP, `osd_best` BEST, `osd_pb` PB, `osd_pos` POS, `osd_GO` GO, `osd_wrong_way` WRONG WAY!, `kph`, `mph`.

## 2. HUD: the port

`race_hud` is installed with the pause menu for every drive. Since F380 it draws the original's own
OSD scene (section 6); the plain panels below remain only as the fallback when `Osd/dial2.pssg` or
the OSD fonts cannot be loaded. The rules in the table (which values, when splits show, wrong way)
are the same for both.
- Each group can be switched off in Screen Setup, as in the original:
  - Lap & Times → lap group;
  - Race Position → position group;
  - Mini Map → minimap;
  - Dials → dial.
- Mini Map and Dials are now real options: `[osd] minimap`, `[osd] dials` in docs/SETTINGS.md.
- The old text HUD keeps only the heading (car / circuit / event) and the status lines.
- The odometer, lap and best holds, split timers and wrong-way delay advance once per simulation
  tick. Flashback restores them with the cars, then runs them up to the selected tick. A fresh
  grid starts them from zero. The odometer measures this grid's distance, independent of profile
  tracking. Pause and Replay freeze the dial animations and drift score roll. On jumping back,
  the points box and combo read the restored scorer directly; a lost combo is not a bank or a fail.

| Group | Port | Rule |
|---|---|---|
| Lap group (left) | LAP n/total, RACE time, LAP time, BEST (mm:ss.hh, section 6.4); after each lap the LAP time shows that lap for 5 s, with the PB pill when it is a new best (section 6.4) | The event's completed laps + 1, capped at the total. Free practice: the lap timer's lap number, no total [I]. |
| Position (right top) | POS n/total. Name pills: the leader and the three cars around the player, with name and position, up for the whole race ([O], recordings of 22 and 23 December 2026 with 2 and 12 cars; before, the port showed them only with the split times). Split pills beside them: the split time | Split times: shown when the player passes a split point (sector end or lap end), for `maxduration` 10 s, at least `minduration` 5 s after a late car's time arrives; the first row with a time shows the race clock, the others the signed difference to it (section 6.4) [D]. |
| Dial (right bottom) | Speed (km/h or mph), gear (N, R, 1…), rpm bar with red zone, GEAR and REV lights, throttle and brake bars, odometer | rpm = engine word +0x1894 × 60/2π against the limit +0x17A4 (rad/s [I]). Scale: the range nearest to the limit + 2000; red zone: from the limit (section 6.8) [D]. GEAR at 0.90 and REV at 0.95 of the limit [D values, I meaning]. The odometer is the distance driven this event [I]. |
| Damage icons | the F333 panel, moved beside the dial | `dial_damage` is part of `dial_main` [D]. |
| Message box (centre) | solo time trial only: countdown number, then GO for 1 s | AUTHORED timing for GO. Races show no box (F590): the original single-player session never starts it (AUDIO_RESEARCH §28). |
| Wrong way (top) | WRONG WAY! | Shown after 4 s moving against the racing line (speed > 3 m/s), hidden after 2 s the right way [D intervals, I reading]. |
| Minimap (left bottom) | the AI racing line (up to 160 points) and a dot per car (player yellow), YELLOW while the player is in a yellow flag's zone (F759) | AUTHORED: the original draws `track_mask` from its own data, with world +Z up [I]. |

Not ported:
- the dial's needle smoothing (the OSD dial has the blur, section 6.4);
- boost (no stock car has it, section 6.4);
- driver name tags (traced, section 6.4);
- offers;
- spectator layout.

Pure functions are unit tested: `lap_info`, `position`, `dial`, `WrongWay`, `map_bounds`/`map_point`.

## 3. Post-race: what the original does

Free race flow `f_post` in `system/flow.bin`; screens in `system/states.bin` [D]:

- **Finish:** `post_race_entry` → OSD off → force feedback off → `post_race_cutscene`
  (`postrace`, skippable) → `post_race_stats_free_race`.
  - The stats screen has `stat type="position"` and `stat type="fastest_lap"`, with select =
    "Continue".
  - Its texts: Race Winner / Podium Finish / Finished; Fastest Lap, "Produced on Lap [LAPNO]".
  - Then `stats_flow_looper` → replay → `results_show_screen` → `post_race_results_generic`.
- **Retire from Race** (pause menu): `retire_race` → replay → `retire_discipline_decision` →
  `results_show_screen` → `post_race_results_generic`. There is no stats screen.
- **`post_race_results_generic`**:
  - title "Race Results", table "Positions", `RaceResultsAnimatedList` of 12 rows;
  - pills in itemflow order:
    - Continue → `end_race_finish_race`, back to the front end;
    - View Replay;
    - Exit → `exit_race_confirm` → `end_race_exit_event`;
    - Restart Race → `restart_race_confirm` → `restart_race`.
- **Columns** [D], from the header set-up at 0x52E4F0..0x52E6A8 (`race_results` branch):
  - `titles.content.position` = Pos;
  - `.points` = Points, only when 0x4C7F50 holds (career [I]);
  - `.driver` = Name;
  - `.time` = Time;
  - `.car` = Vehicle;
  - `.team` = Team.
- **Terminal damage:**
  - `terminal_flash` (1 s) and `terminal_fade` (1 s), then `terminal_damage_delay` (the car's rest,
    at most 2 s, then 1 s; section 6.4), then the crash replay, then the wreck screen.
  - Free race, `fr_terminal_damage`: Restart Race, Retire (link `exit` → `retire_race_confirm` →
    `end_race_exit_event`, leaving the event without the results) and Instant Replay.
  - Test drive, `td_terminal_damage`: Restart Test Drive, Finish Test Drive and Instant Replay.
- **Race end and estimates** come from docs/RACE_RULES_RESEARCH.md. Finalisation can come from the
  front end (0x583B00) or from retiring (0x585E00). An unfinished human makes every AI car still
  racing be estimated.

## 4. Post-race: the port

- When the player finishes, the stats screen appears at once; the cutscene is not ported.
  - The race goes on behind it, with the AI driving the finished car.
  - Continue ends the race (`Standings::finalize`, as the front end's 0x583B00 does [I]) and shows
    the results.
- Retire from Race (pause menu) retires and finalises as before, then shows the **results**
  instead of closing the app.
- Any other way the race ends with the player out, without a finish or terminal damage (which has
  its own wreck screen), also leads to the results, as Retire from Race does
  (`post_race::ended_with_player_out`, AUTHORED). In the original only Retire from Race takes the
  player out like this; here the autopilot's removal of a stuck car does too
  (F1093).
- Results:
  - Rows in classification order, a header and up to 12 cars (the original list's `size="12"`).
  - Pos, Name, Time, Vehicle (each car's model), Team ("--": the prototype has no teams).
  - An extra best-lap column, AUTHORED, because the task asks for best laps; the original shows only
    the player's fastest lap, on the stats screen.
  - Time: the winner's race time, then "+gap" to the winner [D 0x4C8280: blank for zero,
    `+%02u.%02u` below a minute, else `+%02u:%02u.%02u`, truncated hundredths]. A `*` marks estimated times. Cars out show DNF, as in the
    original [M]; places have two digits (`01`) [M].
  - The player's row is highlighted.
- Pills:
  - Continue and Exit (after its confirmation) leave the event. The app has no front end, so it
    closes, back to the launcher.
  - Restart Race (after its confirmation) restarts.
  - View Replay plays the whole recorded race (F360, docs/REPLAY.md); Replay Exit returns to the
    results.
- Terminal damage: the wreck screen appears after the two 1 s transitions [D], then the delay
  state's wait for the car to rest (at most 2 s) and 1 s more [D, section 6.4], so 3 to 5 s after
  the damage. With opponents the cars drive on until then, and the page ends the race. The crash replay plays before the page, as in the original; the page itself is in
  "Wreck screen" below §6.4.
  - Restart, after its confirmation.
  - Retire / Finish Test Drive, after its confirmation: the player retires and the app closes.
  - Replay plays the terminal-damage replay (TERMINAL cameras, the ordinary image) from 10 s
    before the crash to the replay's start (docs/REPLAY.md §6).
- While a post-race screen is up, the pause menu is off and gear presses are dropped. Once the race
  is over the simulation is frozen.
- Best laps:
  - The player's comes from the gate lap timer, or from the event result once finished.
  - AI cars get line-timed laps: `Standings::lap_times` and `best_lap`, measured when the race
    progress passes each lap length. AUTHORED; the original times every car with its own track
    tracker.
- Log: `drive_post_race version=1 … stage=stats|wreck`, `command=…`; `drive_race_result` lines at
  finalisation.

## 5. Tests

- `grid_tools::race::tests::lap_times_and_best_lap_follow_the_line_crossings`.
- `post_race::tests` (unit):
  - stats → results → leave;
  - results pills, Exit/Restart confirmations, View Replay (F360);
  - wreck screen after 2 s, free race and test drive;
  - results rows: order, total and gaps, estimated, out with laps, best laps (the player's
    gate-timed lap replacing the line-timed one), positions;
  - ordinals.
- `post_race::tests::screens_match_the_original_states_file` (asset):
  - the results pills, both wreck screens and the free-race stats types equal `states.bin`;
  - every label and column id is in the English table.
- `race_hud::tests`: dial ratios and ranges, wrong-way intervals, lap group, minimap mapping.
- `pause_menu::race_tests` (asset and private CD01/BP01/DF01, 3 AI opponents):
  - `retire_from_race_shows_the_results_on_*`, run three times:
    - Donington with a Lacetti field;
    - Nürburgring with a BMW field;
    - Istanbul Park with a mixed field.

    Each run drives 500 ticks, then Retire from Race from the menu. It checks the results stage, a
    finalised race, the player retired and every opponent estimated, the BMW label, a frozen
    simulation, then Restart Race from the results.
  - `a_finished_race_goes_through_stats_to_classified_results`: one lap at Donington with the AI
    driving the player's car. Finish → stats (position, best lap) → Continue → results. Checks a
    finalised race, the winner's total time and rising gaps.

## 6. Original look (F380)

18 October 2026, Claude Code. Code: `grid_formats::osd` (reader), `crates/grid-app/src/osd_scene.rs`
(scene, camera, text, animations), `osd.wgsl` and `osd_display.wgsl`, `race_osd.rs` (what the HUD
values drive). Everything is read at run time from the owner's install; no image is extracted into
the repository. Private evidence: worktree `local/race-hud-look/` (`dial2-tree.txt`, `osd-dump.txt`,
`decomp/`, `tex/` decoded textures, `app/data/*.png` renders, `checks/`).

### 6.1 What the files hold [D]

- `Osd/osd_loader.xml` loads `Osd/sceneconfig.xml`, five fonts and `Osd/dial2.pssg`.
- `Osd/dial2.pssg` is the whole HUD as one scene:
  - 423 nodes (244 rendered quads or meshes), 206 shader instances of 11 effect files
    (`osd3d_flat_image`, `osd3d_special_image`, `osd3d_maskramp`, `osd3d_needleblur`,
    `osd3d_reflect_*`, `osd2d_font`, ...);
  - 53 textures (`dial_base`, `dial_needle`, `rev_dials`, `dial_speedo`, `dial_gears`, `lap_font`,
    `time_font`, `minimap_*`, `timer_*`, `flag`, ...) and two DXT1 cubemaps `env_soft`/`env_sharp`;
  - 101 animations: Bezier keys (value, in and out control points) on node translation, Euler
    rotation and scale and on shader parameters (`DiffuseColour`, `alphaScaler`, `scrollX/Y`,
    `glowScaler`, `Ramp`, `blurScaler`), each with named time ranges (`NETIMERANGE`);
  - the camera `camera_dialcam`: perspective, vertical field of view 12.3068 degrees, at z 3320
    looking down -z (half height 357.9 scene units at z 0).
- The stored node positions are the groups' off-screen positions; each group's `on` range slides it
  in (for example the dial from x 810.5 to 452 in 1/3 s).
- `sceneconfig.xml` gives each text node (`rd4text`) a font `parameter`. It indexes
  `Osd/fontDescriptions.xml`: 0 `microgramma_osd` (extruded 3D glyph meshes), 1 `swiss_bold_osd_2d`
  (flat glyph meshes), 2 `micro_drift`, 3 `micro_lap`, 4 `swiss_time` (glyph quads into
  the scene's `drift_font`, `lap_font` and `time_font` atlases). The fonts hold
  `NEFONTMETRICS` (ascender, descender, 1000 units per em) and per glyph `NEGLYPHMETRICS`
  (advance, bearings, physical size) and `NEGLYPHKERN` pairs.
- Text nodes are one box quad each; the box's place around its origin and its height are all
  the scene says about alignment and size.
- grid.exe [D, decompiled privately]: the `aspectratio` attach (0x8D5CB0) formats the screen aspect
  with `%1.2f`, cuts it to three characters and plays the layout range of that name (`1.7` 16:9,
  `1.6` 16:10, `1.3` 4:3, `1.2` 5:4); a name without a range (0x8D5900) changes nothing, so a 20:9
  screen (`2.2`) keeps the default layout, the 16:9 one.
- Ranges used: `gear` `R N 1..9`, `mph_kmh` `mph/kmh`,
  `outer_face` `12/10/8`, `object/position_pill=N` `normal/player/first`, `playerN` and
  `splittimeN` `in`, `messagebox_anim` `expand`, `anim_helper` (wrong way) `in/out`,
  `object/flag=flag` `in/out`, `object/pb_wr=*` `on/off`, the pedal gauges and damage icons
  `start`, `redzone` `start`, `needle` 0..3.333 s.

### 6.2 The port

- The scene renders through its camera into a transparent image at the 3D view's size, drawn as the
  lowest UI node (premultiplied). The pause menu, post-race screens, front end and touch zones stay
  above it, and the 3D post-processing does not touch it (AUTHORED composition). Nodes become Bevy
  entities in the saved hierarchy with the saved transforms; animations are sampled every frame.
- Window resize (F737): the image follows the UI camera's size, so a resize (maximising the window,
  a phone rotation) replaces its GPU texture under the same handle. A Bevy 0.19 UI material builds
  its bind group only when the material asset changes (`PreparedUiMaterial` tracks no image
  dependencies), so `set_size` also touches the display material. Before that, the screen kept the
  old texture after a resize: the whole OSD (dial, timers, position, minimap) stood still as it was
  at the resize while the race went on (owner playtest of ee26c2ebc427, window maximised to
  2560 × 1369 mid-race). The render world prints `osd_display bound=B size=WxH` when the binding or
  the texture size changes (`check_display`); `bound=false` is a stale OSD on screen.
- Texture addressing (F739): each texture keeps its own `wrapS` / `wrapT` [D]. 48 of the 53 clamp
  (value 2): the needle, its blur, the dial faces, every sprite. 5 repeat (value 1): `dial_odo` and
  the drift combo strips, which scroll past their ends [I: 1 repeat, 2 clamp, from which ones
  scroll]. The port used to repeat every texture. Bilinear filtering and mips then pulled a
  sprite's opposite edge into its far edges: two thin white lines beside the needle and its blur
  (owner screenshot, prototype ee26c2ebc427, at 0 km/h).
- Shaders (`osd.wgsl`) and text: as the original computes them, section 6.8. For contrast over sky,
  generated glyph meshes get a dark edge (AUTHORED): four offset instances under the face in the
  same sorted draw. Offsets use the current target size, not the glyph's distance from the camera.
  Text on a plate of its own (a `*pill*` mesh as its parent or beside it: running order, split times,
  name tags, points, messages) gets no edge: it is see-through, and the dark copies showed through the
  letters (leader's row 107 in the original, 55 in the port before; F2206). The clock, the
  laps and the place stand free and keep it. Opacity cannot tell them apart: the clock has 0.6 too.
- Values to times [I]: speed and odometer digits at digit/6 s (the atlas steps), three speed digits
  with leading zeros [O], seven odometer drums with tenths on the red one; the needle at rpm/scale of its
  240 degree sweep; the red zone from the rev limit (section 6.8);
  pedals over `start`.
- Shown: lap group (LAP n / total, RACE, LAP, BEST, PB pill after a new best), position number,
  slash and total, the name and split pills (player1 on top, rows in place order; `first` for the leader, also when it is the player [O], else `player` or `normal`), dial with
  speed, gear, needle, red zone, gear and rev lights, km/h or mph, odometer, pedal gauges, damage
  icon panel, countdown box, wrong-way pill, minimap frame with the flag, which plays `in` while the
  player is inside an active yellow flag's zone, as 0x6BA460 (F759; before, it played for the
  chequered flag; docs/RACE_RULES_RESEARCH.md "Flag system").
- Minimap [D] (F777): a chase-camera view of the flat track inside the
  `track_mask` ring, the player arrow fixed below the centre pointing up, one opponent disc per car
  projected from the same camera ("Minimap [D]" below). The port hides the mask quad and draws the
  parts itself, each through the mask's texture (`race_osd::minimap`, `MapView`, `MapLine`).
- The OSD is off while the pause menu, a post-race screen, a replay or the front end is up
  (`post_race_entry` turns it off [D]; pause and replay from the original's pause frame [I]).
- Screen Setup still hides the four groups.
- Wider than 16:9 (AUTHORED): the original keeps its 16:9 layout. The port continues the layout's
  own slope (`anim_right` X 0 at 16:9, -52.82 at 16:10: 297 units per aspect unit) so the groups
  stay near the edges.
- Touch controls (P11, AUTHORED): the minimap and the dial stand in the upper corners (section 6.10),
  and the app's help strip moves under the top buttons. Without touch the help strip is a small
  bottom-centre line (it used to cover the lap group).
- Independent driving UI roots (help, endurance clock and fallback drift score) follow
  `race_hud::osd_hidden` after Replay restores its saved visibility. Returning to Pause keeps
  them hidden; resuming brings them back. The clock also follows the lap-timer option. The
  text fallback for a missing OSD scene applies the same rule to its six groups.
- Phone: `tools/push_android_data.ps1` (and so `build_android.ps1 -BundleData`) now also copies
  `Osd/` and the five OSD fonts (about 3.6 MB); without them the app falls back to the panels.
- Drift groups: `drift_osd` drives the meter, the points box and the combo panel in drift events
  (section 6.5); the text panel of `drift_event` then stays hidden.
- Not ported: boost, chat, driver name tags, offers, the cutscene/post-race
  and pause-menu art (front-end packages, not this scene).

### 6.3 Checks

- `grid_formats::osd::tests`: Bezier sampling; the asset test reads dial2 (counts, camera, the
  `1.3` layout value -134.6, the needle and its blur clamp, `dial_odo` repeats, 5 repeat), the cubemaps, `sceneconfig.xml` fonts and all five fonts with metrics
  and kerning.
- `osd_scene::tests`: metric layout (baseline, kerning, alignment); asset: `0:05.600` in
  `swiss_time` sits on its baseline inside `race_time`'s box;
  `a_resize_rebinds_the_display_material_to_the_resized_image` (a new size modifies the display
  material, an unchanged size does not).
- Interactive window (F737): `py -I tools/hud_window_check.py EXE SETTINGS OUT_DIR` starts a silent
  autopilot race in a 1280 × 800 window, resizes the game's own window mid-race (no focus change, no
  keys) and passes when the last `osd_display` line has the new size and `bound=true`;
  `--expect-stale` shows that it catches the defect. It also saves window shots before and after the
  resize through `GRID_WINDOW_SHOTS=S,S,...` (`frame_pacing.rs`, `<data dir>/window-shot-S.png`, game
  real time after loading; interactive window only).
- `race_osd::tests`: aspect range names (`2.2` for 20:9), red-zone angle, speed digits,
  `needle_blur_follows_the_needle_speed`.
- `race_hud::tests` (split pills): `split_rows_show_the_leader_and_three_around_the_player`,
  `split_times_read_as_a_race_clock_then_differences`, `split_pills_show_ten_seconds_and_five_after_a_late_car`,
  `a_completed_lap_holds_its_time_and_the_record_pill_for_five_seconds`.
- Interactive split pills (F763): `hud_window_check.py ... --expect-splits` also requires an
  `osd_splits` line (race_osd.rs, printed when the shown pills change) with a race clock and one
  with a signed difference after the resize.
- Interactive penalty pill and brake light (F770): `--expect-penalty` (pro touge) sets
  `GRID_SMOKE_CONTACT` (one player contact counted through the normal penalty path S seconds after
  GO, `--contact-at`, default 30) and requires an `osd_penalty` line; `--expect-brake` (a circuit
  with class tables) requires `speed_advice ... loaded=true` and counts `osd_brake` lines (the
  light starting to flash).
- Offscreen renders (Donington, 11 AI, autopilot, tick 1500): `r3-16x9.png` 1920 × 1080,
  `r4-20x9-touch.png` 2400 × 1080 with touch zones; inspected: texts, dial, red zone, minimap and
  markers in place; with touch zones nothing overlaps a zone.

### 6.4 Original HUD logic from static analysis (F763)

Read from the unpacked executable with `tools/re/grid_re.py` (no live runs). Addresses are in
`docs/re/symbols.tsv`.

Split pills (`playerspositioninterface`) [D]:
- Trigger: 0x6BBB70 starts the display when the player car passes a split point (each sector end
  and the lap end, the same events the lap timer reports).
- Rows: 0x6BB9E0 picks four rows: with four or fewer cars, or the player first or second, the top
  four; otherwise the leader plus three consecutive places around the player (the player and the two
  cars ahead when the player is last, else the car ahead, the player and the car behind).
- Texts: 0x69F010 fills the rows in place order. Each car shows a time only once it has passed
  that split itself. The first row with a time shows that car's split time as a race clock
  (0x69EA10, `mm:ss.hh`), every later row its signed difference to that time (0x69EAB0, `+`/`-`).
- Late cars: 0x6A6A00 fills a car whose time arrives while the pills are up and raises the remaining
  time to at least `minduration`.
- Durations: the constructor 0x6B5240 defaults to 5 / 2 s, the config overrides them with
  `maxduration` 10 and `minduration` 5; 0x6AC650 copies them into the controller. 0x6B94C0 hides the
  pills when the time runs out.
- Pill flip: `playerN` `in` (0 to 0.333 s) turns the pill about X from -90 through 0 to +90
  degrees. The `playersposition` attach (factory vtable 0xCEBF24, object vtable 0xCEBEA0) binds
  `object/position_pill=N` (0x69F460), `splittimeN` (0x69F4E0) and the row texts (0x6A7050), and its
  reset 0x6A7180 selects `in` and seeks to fraction 0.5 (0x8D2AA0, 0x8D5820), so the pill rests face
  on at the range's middle [D]. The port flips a pill in over the first half when it appears and out
  over the second half when it goes [I]; playing the whole range left the pills edge-on (F763,
  found in the window shots).
- Pill colour: `object/position_split=N` (bound at 0x69F560) has no motion of its own; its ranges
  `normal`, `player` and `first` (each with a following `end*` range) key the `drift_combo_pill` and
  `split_pill_text` DiffuseColour and AlphaScaler, like `object/position_pill=N` does for the name
  pill. Each split range fades the pill's alpha in from 0 (to 0.55 normal, 0.9 player, 0.8 leader;
  colours grey, black, orange), so the port plays the row's range once and rests at its end, while
  the name pill is held at its range [I]; held at a range's start, the split pill stayed invisible
  (F763 window shots).
- Port: `race_hud::SplitTimes` records every car's split race times from the lap timers (player)
  and the opponents' `lap_events`, `SplitDisplay` keeps the 10 / 5 s timer, `position` builds the
  rows. Earlier the port showed the car ahead, the player and the car behind for 5 s after each lap
  with distance gaps (AUTHORED).

Needle blur [D]: 0x69D100 binds `needle_blur_up` and `needle_blur_down`; 0x69CFC0 runs every frame:
a smoothed copy of the needle moves 0.4 of the way to it each frame (the port: per 1/30 s, AUTHORED, so the blur does not depend on the frame rate), the lead of the needle over the
copy, scaled by 30, drives the up blur, the negative lead the down blur, each clamped to 0..1 with
dead zones under 0.01 and over 0.99. Port: `race_osd::needle_blur`, seeking each blur animation to
that fraction of its duration.

Excessive-speed brake light (`excessivespeedindicator threshold 10 lookahead 2`), in 0x6BA460 [D
reading, I meaning]:
- severity = (speed - recommended) / threshold, capped at 1, where the recommended speed is read
  `speed × 1 s + lookahead` metres ahead along the lap;
- the light flashes on a 0.3 s cycle and stays steady below severity 0.5.
- The recommended speed comes from 0x99B9F0, a byte-quantised speed table per vehicle class (vehicle
  manager +0x4B0), linearly interpolated between 1 m cells. It is not built at run time: each route
  ships it in `reducedmechanics.jpk` (the "reduced mechanics" simplified car model), loaded by the
  "rm track" resource callback 0x5F68E0 [D]:
  - `track.rm`: 17-byte nodes about 1 m apart (centre as three 24-bit big-endian values, minus
    0x800000, × 0.005 m; signed half-extents in bytes 9-11; byte 12 / 255 a lateral fraction; bytes
    13-14 / 127 a unit vector) [D 0x9C95D0; V on Donington and Washington]. The lap length is the
    node count − 1 plus the closing gap.
  - `<class>.rm`, one per `ai_vehicle_type_track` class (touring, gt1, lmp1 …): a big-endian float
    scale, two 256-entry acceleration tables (512 floats), then two bytes per node, a full-pace and a
    slower profile [D 0x99B6D0; V 13 classes]. Speed = byte × scale [I: m/s].
  - The HUD (0x99B9F0) reads the player's class table, full-pace profile, at the player's distance
    along the node chain plus the lookahead (0x9C78D0 projects each car onto the chain) [D]. The
    same table, blended toward the slower profile, drives the Virtual_Performance path and the
    spawn speed 0x915170 (20 m/s without a table).
  - Without the player's class file the recommendation is FLT_MAX and the severity stays 0 [D].
  - Projection [D 0x9C78D0, 0x9C7550]: each segment's closest point (3D, clamped), distance = (node
    + fraction) × spacing, wrapped into the lap; a local search of the segments within 2|v|dt + 3 m
    of the last fix; farther than 60 m from the chain a coarse scan of every 30th node (every node
    for the first fix). The 3600 m² test also needs a field +0x18 > 60 whose meaning is open; the port
    rescans whenever the local search is farther than 60 m.
  - Light [D 0x6BA460]: the severity goes to the `brake_light` animation (+0x258) through the
    animation's slot 0x2C (command vtable 0xCEC6AC, execute 0x6C01A0); the node (+0x260) is shown
    steadily up to `startflashSeverity` 0.5, above it a timer (+0x2AC) counts down from
    `flashinterval` 0.3 s and the light is off while the timer is at or above `lightoninterval` 0.7 ×
    0.3 s (show/hide command 0x6C0FD0). Haruna's routes ship only `dummy.rm`, so touge and drift
    events show no warning.
  Port: `speed_advice` (grid-app) reads `track.rm` and the player's `<ai_vehicle_type_track>.rm`
  at race start (log line `speed_advice ... loaded=`), locates the player each frame and sets the
  severity; `race_osd::brake_light` seeks that fraction of the `brake_light` animation [I: what slot
  0x2C does with the value is not traced; the needle blur seeks a fraction the same way] and flashes
  the node. Speed is the velocity's magnitude [I: the original reads car+0x1648]. Unit tests on a
  synthetic pack; an ignored test checks every route with a touring table against its AI line. Classes
  that only an extra content pack adds: docs/DLC_PACKS.md section 4.1.

Minimap [D]: a camera view of the track drawn by the `rd4minimap` attach.
- Values: the HUD (0x6BA460) reads the DB `track` columns `minimap_zoom`, `minimap_dist_behind`,
  `minimap_dist_above` (Donington 200/116/110) and sends them through 0x6C0F80/0x6C01C0; the execute
  0x6C1AB0 calls 0x6A38E0, which stores zoom +0x28, behind +0x5c, above +0x60 and a not-drift flag
  +0x64 in the controller.
- Setup: 0x6B1260 calls 0x6C0680, which fills the defaults: FOV 60 (+0x24), zoom 500, target height
  10, track half-width 0.03·zoom, track colour ARGB 0xEFD2D2D2, highlight 0xFF414141 alpha 202 (only
  with a highlight index), start/end colour 0xFF212121, player size 0.13·zoom, opponent size
  0.1513·zoom, start/end sizes 0.0742/0.0099·zoom, behind 116, above 110. 0x6AB8D0 copies the block
  into the controller and builds `minimap_database`/`minimap_root` (near 0.1, far 10000),
  `minimap_alphacamera` (−1..1) and the render instances (opponent, player, track 0x6A3DF0,
  start/end, final); 0x6A3490 creates the render targets.
- Camera 0x6B28A0: the car's height is ignored. With f the flat unit forward, eye = (x − f.x·behind,
  above, z − f.z·behind), target = (x, 10, z), up Y (lookAt 0x5E3330). Then it draws the track
  (0x6B2330 → 0x6B1610), start/end (0x6A4D10, only with the +0x64 flag), opponents (0x6AB520,
  billboards on the camera axes, size·zoom) and the player (0x6AB1A0).
- Ribbon 0x6B1610: per route node (closed routes add a closing pair) two vertices at
  node ± side·w with y 0, w = 0.03·zoom (Donington 6 m each side), vertex colour from the ARGB.
- The nodes are the points of the route's `progress_track.xml` (record 0x40 bytes, parsed by
  0x9163E0), closed when its `track type` is `circuit` (route object +0x44, 0x909EF0). It is the
  middle of the road, not the racing line of `ai_track.xml`.
- Start and finish [D] (0x6A4D10): a circuit with one route shows its start line, a point-to-point
  track the start and the finish. The mark is a quad from −1 to 1 (0x6A4940) scaled by 0.0742·zoom
  across and 0.0099·zoom along the track, in 0xFF212121. The markers are such quads too (0x6A40E0,
  with the texture mirrored left to right), so at zoom 200 the player's is 52 m wide.
- Compositing [D]: the ribbon's program writes its vertex colour, blended by its alpha into a cleared
  target with colour and alpha alike. The target, icons included, is laid over the frame through
  `minimap_mask.tga` (`osd_minimap`: colour of the target, product of both alphas) with the
  material's `alphaScaler` 0.9. The ribbon therefore arrives as 0.772 grey at 0.79 opacity, 158 of
  255 over a dark ground [V: measured 158 in three recordings], the white arrow as 229 [V: 227 to
  230], and all of it fades out between about 0.72 and 0.94 of the ring's radius.
- Port: `race_osd::MapView` reads the three columns through `track_model` (route key, venue
  fallback; defaults 500/116/110 otherwise) and builds the same view and a 60° projection.
  `race_osd::MapLine` holds the points and the marks. Ribbon and marks are cut to the near plane and
  to a 64-gon of the ring (AUTHORED) and drawn in the overlay with the mask's texture (`osd.wgsl`
  mode 9); the markers have the original's size in the world and fade as a whole by their middle
  (AUTHORED fit of the mask). Without a target of their own, parts that overlap blend one by one: a
  sharp bend is up to 12 levels lighter where the ribbon covers itself. The original's target also
  has fewer pixels than the screen, so its map is softer and about 1.5 pixels further right and down
  at 1080p [I: half a texel]; the port's is sharp.
- Order: ribbon, start line, opponents, player, as the original draws them. The panel is tilted against
  the camera, so all parts sort at the ring's centre by their own depth (`map_sort_centre`). Sorted by
  their own middles, the ribbon covered the player's arrow on some bends.
- `minimap_file_string` [I: a per-track model; its loader is not traced, and the camera draw does
  not use it].

Post-race cutscene (`cutscene/postrace.xml`) [D]: damage off, the AI takes over with a RaceOver
cruise at 40 then 30, the OSD off. Porting it needs an AI cruise behaviour in the simulation.

Lap time hold and PB/WR pill (the lap interface, constructor 0x6B3950, vtable 0xCED0C8) [D]:
- 0x6B85C0 runs every frame: when the player's completed lap count grows, the LAP timer shows the
  lap just completed (0x6B3C90) and a 5 s timer starts; when the count drops (a restart) the timer
  is cleared; while the timer is out it shows the running lap (0x6B3C00).
- The constructor subscribes to `BroadcastMessage_NewPersonalBestMessage` and
  `..._NewWorldRecordMessage`, which only raise a PB or WR flag (0x69E1E0, 0x69E1D0).
- 0x6B3AF0 binds `object/pb_wr=lap_record` and `pb_wr_lap_text` (in dial2.pssg the pill's `multiplier_text!0`); 0x6B7A90 writes `osd_pb` (or
  `osd_wr`, which wins) into the text and plays `on`; once the 5 s timer is out it calls 0x6B2D00,
  which plays `off`. The `best__record` and `race_record` pills are not bound by any code.
- World record [D]: the lap-record object (vtable 0xCE115C, built by the race setup near 0x67A976
  through 0x5D0BE0) checks each completed lap in 0x5C3890: PB through 0x5C36C0 against its PB lap
  (+0x3c), WR through 0x5C3790 against its WR lap (+0x38), which posts `NewWorldRecordMessage`
  (vtable 0xCB154C). It then loads the record to beat: the `world_record` row of the track model
  whose `vehicle_grade_id` equals the player vehicle's. Not traced: where the PB and WR laps come
  from (a saved profile or ghost file, `ghostlaps/%s%d.xml` [I]).
- Port: `race_hud::LapHold`. The PB source is the session best [I: what the original compares
  against is not traced]. A new best under `race_hud::WorldRecord` (that DB row for the player's
  car) or under a lap that beat it earlier in the session shows `osd_wr` (F777);
  a beaten record is not saved [I]. Before, the port showed `osd_pb` on the
  `best__record` pill for 5 s and never held the completed lap time (AUTHORED).

OSD timer format [D]: the LAP and RACE texts are written with `%02u:%02u.%02u` (0x69E050 for
the lap, 0x6B3D30 for the race): whole minutes (hours included), seconds and truncated
hundredths, capped at 1:39:59.999, so `99:59.99`. Port: `race_hud::osd_clock`, used for LAP,
RACE and BEST [I for BEST, whose writer is not traced]; the empty text `--:--.--` is AUTHORED.
Before, the port wrote `0:05.600` (AUTHORED).

Results list formats [D]: the list fills `list.%d.anim.content.time` with 0x4C8200, which writes
the Le Mans results format (0x908860, `grid_tools::race::format_lemans_time`), and
`list.%d.anim.content.difference` with 0x4C8280: `+%02u.%02u` under a minute, else
`+%02u:%02u.%02u`, truncated hundredths, a blank for the first row (callers 0x540373, 0x542037,
0x54225A; the Touge stats' difference 0x51EB72 uses it too). Port: `post_race::time_text` writes
the winner's time and the others' differences in these formats; the original gives every row
both a time and a difference, the port's one Time column keeps its AUTHORED layout. Before, it
wrote `0:05.600` and `+3.072` (AUTHORED).

Penalty pill (touge only) [D unless marked]:
- 0x6B3380 binds `header_text`, `penalty_text` and the anim `object/penalty_pill=penalty` of the
  HUD widget at HUD+0x6CC (ctor 0x6A5ED0, vtable 0xCEC820, no per-frame update) and hides it; the HUD
  setup hands it to the touge state (0x631130, touge+0xEC) for every race.
- The touge tick 0x64E1E0 counts a pending penalty when the contact window (2 s) ends. For the
  player's car only it calls 0x6B3500 (minor, 2 s) or 0x6B3630 (major, 10 s): the header gets
  `osd_minor` / `osd_major`, the text `"+%d"` of the seconds; the pill shows and plays `small`
  (0-1.5 s) or `big` (1.833-3.333 s) from its start, and the range end hides it (anim flags 3).
  Penalties of the AI car count but are not shown. Reset 0x6B3410 writes `<penalty>` and hides it.
- Port: `touge_event::TougeEvent::pill` records the player's newly counted penalty;
  `race_osd::penalty_pill` sets both texts, plays the range and hides the pill when it ends.

Wreck-screen delay [D]: `StateTerminalDamageDelay` (vtable 0xCDA548; 0x5A5990 is only a shared
base-class stub) ends by itself. Enter 0x57F140 zeroes its timers. Update 0x57F1A0 waits for the
player's car to rest (angular speed ≤ 0.1, linear ≤ 0.5 [I units: rad/s, m/s]), giving up 2 s
after entering the state, then counts 1 s. At the rest moment, before the 1 s, it sets the
camera director's TERMINAL flag (director ctx+0x2254 → +0x14, field +0xD20 = 1) and calls
0x92D110(1, 0), 0x92D400(0) and 0x92D450 [D]; the flag stays set through the crash replay (REPLAY.md
§6). Its link check 0x58E2E0 returns "done" then (or at once
when `FinalBoundary` 0x5EBC90 disqualified the car). Its clock is the replay controller's step
(0x944430). Exit 0x57F170 stores the state's total time in 0xE6DFF8, which the terminal replay's
rewind (0x596C90) adds. Afterwards `flow.bin` plays the crash replay
(`instant_race_replay_silent`) and the wreck menu comes on its exit (action 0x20). Port:
`post_race::on_wreck` waits the two transitions, the rest (at most 2 s) and 1 s; `post_race::update`
then plays the terminal replay (`Replay::request_terminal`) and the wreck menu shows on its exit
(round 5; before it the port showed the menu first). During the two transitions the image blends IG_whiteout →
TerminalFX_01 → the ordinary image and the game runs in slow motion (docs/FLASHBACK.md §2.5).

Two fields of the OSD owner select the layouts below: F = owner+0x1FC, the competition-format
enum of DISCIPLINES.md 1.1 [V: the drift handbrake hint shows only for F 2..4, and the stacker
dispatch 0x6BB0C0 jumps on F 0..8 in the same groups], and T = owner+0x1AC (values 1..4, meaning
open).

Driver name tags [D: bind 0x6B0540, update 0x6BF070]:
- The update runs while +0x2A8 is set and the game mode is not 2; its first frame hides every tag.
- T 2, normal path (0x6BD0B0): tag 0 (`object/driver_id=driver_id_01`) shows the rival;
  `driver_id_team` shows the team-mate (0x6AAB90). A rival who is the team-mate is dropped; no
  rival and no team-mate hide the tag. The rival [D]:
  - only in career mode (`[game+0x23D0]+0x50` = 0) with an event object E (mode object 0x640020,
    its virtual 0x80) whose kind E+0x44 is 0, the player's own event (not an offer);
  - E's virtual 0x2C (0x67CF00) returns E+0x34, the race index within the event;
  - when the car count (+0x280) changes, 0x6BD0B0 calls 0x6B0C40, the team-mate lookup 0x6AAB90 and
    the rival lookup 0x6BCE60. 0x6BCE60 clears +0x284; for a race index > 0 it builds the event
    standing (0x66FF70) and takes its entry 0 (0x6C2D30, 20-byte entries), the championship leader.
    Unless that driver is the player (+0x1C = 2) it finds the race car with the same driver (the
    provider's slot 0x2C count and slot 0x30 get, the driver at vtable +0x58) and stores it in
    +0x284;
  - for race index 0 with more than two cars the rival is chosen every frame: provider slot 0x40(0),
    the car in race position 1, or slot 0x40(1) when that car is the player.
- T 2 with a driver offer of objective type 2 (0x6BD480, 0x6BD6B0): up to seven cars of the named
  team (0x6AA900, by the driver's team), nearest first along the track, on tags 0..6. Port:
  `[game] rival_team`, `name_tag::TeamToBeat` (F1985).
- T 3 (0x6BD900; probably online, it also drives the chat box [I]): the two nearest cars on one
  side and the nearest on the other; the `wrongway` tags when the car's byte +0x1550 is set. Skipped
  for F 3 and 9; the distance is Euclidean for F 4, else signed along the track (0x90BDB0).
- Limits (0x6A80A0): hidden beyond 60 m (0xDB4F60); alpha = base − min(|d|/60, 1)^3 × (base −
  [0xE6DFF4]): the fade range 60 (0xDB4F5C), the exponent 3.0 (0xDB4F68), and the minimum
  [0xE6DFF4] is in .bss with no writer found, so 0 [I]. The alpha goes to parameter 2 of seven
  parameter tables at +0x120 (stride 0x1C), one per tag part; the bases at +0x210 are the parts'
  authored material alphas [I]. Text: the position ("%d", 0xCB86FC), the name (32 characters) and
  the nationality flag: `driver.nationality_id` → `nationality.flag_id` (0x69C860), shown as the
  `flag` part's scrollX = (n / 9) / 7 and scrollY = (n mod 9) / 9 (0x6A0820, parameters 0 and 1);
  −1 or a cell outside 0..1 hides the flag. Anchor (0x6B0820): the car position raised by
  1.5 + 0.04 |d| m, projected; behind the camera it goes off screen, with no edge clamp. The tag
  plays the "expand" range (`driver_id_team`'s range also animates the name pill's colour).
- Depth: the constructor (0x6AA780) sets −20, −40, −60 and −80 at +0x2B0. The nearest car's tag gets the
  first, the next nearest the second and so on, in all three modes. So a nearer tag covers a further one
  (the size differs by 0.6 % a step: the layout's camera is far away). Nothing moves tags apart that overlap. With five or more tagged cars T 2
  reads past the four values. Port: `name_tag::depth`, which goes on in steps of 20 (F2000).
- Open: what T and game mode 2 are.
- Port (name_tag.rs, F782): the team-mate's tag in a race with `[game] teammate` (the career
  field's team-mate, F771). d is the signed distance along the AI racing line (the route's
  `reset_line`, wrapped the short way round a closed circuit), |d| for the fade and the lift;
  Euclidean without a line. The lift is along world up [I: the original's up vector is not
  traced]. The anchor is projected with the 3D camera and placed where the OSD camera's ray
  through the same screen point meets the tag group's plane (at its depth under the
  layout). Each part gets its own material copy for the faded alpha and the flag cell
  (`Osd::fade`, `Osd::scroll_x`/`scroll_y`).
- Port, rival (name_tag.rs, F785): the race takes `[game] rival = leader | K`
  (SETTINGS.md). `leader` is the first-race rule (the race leader, the second car when the player
  leads, more than two cars); K is opponent K, the career's standings leader (`RivalRule`;
  `RivalRule::for_event_race` is the career-side rule). The rival's flag comes from its driver id
  (one database read at race start). Both tags share the placement, fade and flag code; logs
  `osd_tag ... tag=rival`. The career writes the line for the player's own events
  (`career_screen::rival_line`, F786); any other race has a rival only when its settings name one.

Boost [D: bind 0x8EFA60, dial start 0x8EFD50]: the only reader copies the player vehicle's +0xDE4
block into a flag and shows or hides the `boost` animation (0x6C1030, 0x6C0050, 0x8CFE00); no value
is displayed. Vehicle+0xDE4 is a per-car feature (the `speed_boost` bonus switches it on too, [BONUS_CODES](BONUS_CODES.md)) loaded from properties byte 0x4D7, tuning CSV
column 153 (`vehicle_properties.rs`), which is 0 in all 45 car CSVs of the install [V], so the
indicator never shows with stock data. The port keeps it hidden (and vehicle preparation rejects a
nonzero value).

Stacker re-flow [D]: the attach type "stacker" (0xD0A974; constructor 0x8D52D0, vtable 0xD0AB20;
factory probably 0x8D5370 [I]). Build 0x8D3730 collects up to 32 children with their rest
translations, sorts them by rest y (top first, 0x8D0620), gives each the authored y gap to the
next child (the last reuses the previous gap, 0x8D0670) and starts the cursor at the top child.
Reset 0x6C1510 (0x8D35D0) puts every child back at rest; Append(name) 0x6C1570 (0x8D3670) sets the
child's y to the cursor and advances the cursor by its gap. Only y moves, at once. Groups not
appended keep their rest position; visibility is separate (0x8CE5F0). The lap-time stacker
(+0xB0C, bound by 0x6B7800) is laid out once (0x6BC3E0 → 0x6BB0C0) by F:
- F 0/1 (0x6B7D10): T 1 race, lap; T 2/3 race (+ lap) when provider slot 0x24 is true, else main,
  race (+ lap, best), the bracketed parts dropped when byte [+0x7C8]+0x655 is set; T 4 lap, race,
  best;
- F 2-4 drift (0x6B7BF0): T 2/3 only; race for F 4 with slot 0x24, else main;
- F 5/6 touge (0x6B8400): T 1 race, lap; T 2 main (not for F 6), race;
- F 7/8 offers (0x6B80F0): main, a group whose name the decompile hides, best and offers.
The position stacker (0x6B4E00, 0x6B4F90) appends `position_group` (T 2/3 with more than one car,
or T 2) and `split_group`. Not ported: which layout a port event gets depends on T and slot 0x24.
T's source [D]: 0x5F4C70 writes T (data+0x1AC) and F (data+0x1FC) from M = [[game+0x234C]+0x80],
a field of the race-setup object (constructor 0x5EA0D0): M 0 or 2 → T 2, M 3 → T 3, M 4 → T 4,
any other → T 1.
M's writer [D] (static trace, F810): the only store to race setup +0x80 is 0x611F30, which runs
once per race-setup object (its flag +8). It finds the setup through the type key 0xE5EBEC (the
setup registers itself there, 0x4CE0A0) and also calls 0x60BEF0 with M. Its one caller 0x582BF0
(a virtual, .rdata 0xCD8D38) picks M = 2, or 4 when the game mode `[game+0x23D0]+0x50` is 4 (test
drive), or 3 when the online session `[[[x+0x1048]+0x1058]+0x1CC]` (0x6D9B20, as in 0x6572D0 and
0x6F9D70) exists and its flag (session+0x10)+0x30 (0x8D9480) is set. The constructor 0x5EA0D0 does
not set +0x80, and no other function that loads `game+0x234C`, uses the type key or is a setup
virtual stores there. So T is 2 for every offline race, 3 online and 4 in a test drive; T 1 is not
reached through this writer. [I] The online flag means an active online session; not traced
further.

Lap-time layouts for T 2 (every offline race) [D, F814]. The layout first hides every group
(0x6B2D80), then appends elements; an element (classes 0x6B3760, vtables 0xCEC82C..0xCEC850)
binds a slot's `{slot}_group`, `{slot}_title` and `{slot}_time` and shows the group through
0x8D4670 (hide 0x8D46A0). Provider slot 0x24 (index 9) is the time limit: 0x80E5E0 is true only
for the time-limited race type 3 (Le Mans) and gives the time left, max(24 h - race time x clock
scale, 0). Elements:
- lap counter (+0x218) in `main_group`;
- race time (+0x2A0, activate 0x6B3840) titled `osd_time` (TIME, not `osd_race`);
- remaining time (+0x570, activate 0x6B40A0, update 0x6B4110) titled `osd_time`, hours:minutes
  rounded up (0x69DF40: hours 0x9085C0, minutes mod 60 0x9085F0, +1 minute when seconds 0x908640
  are left, carrying into the hours), or minutes:seconds (0x69DF90) in mode 4 (drift freestyle);
- lap time (+0x340), with the `lap_record` pill;
- best lap (+0x400, activate 0x6B3E80, update 0x6B89C0) titled `osd_best` (`osd_world` with
  +0xB2). When the record index changes to a time earlier than the cached one (0x9084C0 is the
  unsigned 64-bit microsecond "less than") it writes the time and shows the row; with flag +0xA0
  set the row hides again after 5.0 s (0xCED5C8), else it stays. Activate caches index count - 1
  and the largest time (0xE6E160), so the first best lap counts.
The layouts, top down: F 0/1 with a time limit: remaining time in `race_group`, best (popup) in
`lap_group`; F 0/1 without: lap counter, race time, lap time, best (popup); F 2/3: lap counter;
F 4: remaining time (minutes:seconds) with a time limit, else nothing; F 5: lap counter, race
time; F 6: race time. Byte [+0x7C8]+0x655 drops the lap and best rows and the drift start hint. It is
the online lobby's flag [D]: the constructor clears it, and its only setter 0x536150 is a
method (vtable 0xCC5E60) of `ScreenNetBase` (class factory 0x55D780), a base of the online screens
(`ScreenNetVoteEvent`). Offline it stays 0 [I: no offline screen seen with this base], as in the port.

Ported (F814): `race_osd::lap_layout` (the table above), `race_osd::reflow` (build and append on
the rest y read from dial2 by `Osd::children`/`Osd::rest`), `hours_minutes`/`minutes_seconds`
and `BestRow` (the popup). `race_hud::LapStack` gives the format and remaining time.
Freestyle subtracts the trial's elapsed seconds from its configured limit. It starts at the
full duration, follows Pause, Flashback and Restart, and uses `MM:SS` in the OSD and plain HUD.
Only timed Le Mans applies the 24-hour clock scale.
The selected Touge format determines the layout independently of the
two-leg penalty state: Pro shows laps and time, Midnight only time. The port has no online
or test-drive layouts (T 3/4). Each layout change prints `osd_stack groups=...`.
[I] the race row shows only once the race clock runs (the original's update shows it from
activate; not traced whether the value is blank before the start).

Not traced yet: the post-race art.

### 6.5 Drift OSD

The original drives three groups from the player's drift scorer (`grid_tools::drift::Scorer`,
field offsets as in that file). The race OSD's per-frame bridge 0x6BB130 runs while the scorer
exists and an OSD flag is set [D] (+0x444, set by 0x69E3E0 at the first frame with a scorer).
It posts small commands that the combo attach executes later; the port calls them in the same
order (`drift_osd::DriftOsd::update`).

- Meter (`object/drift_main=drift`, bind 0x6B48D0, update 0x6B8D60) [D]: the signed slip value
  (scorer +0x50, −1..1) is smoothed by s += (x − s)·0.3 per frame; `car` seeks to p = clamp((s+1)/2),
  `meter_left` to clamp(1 − 2p), `meter_right` to clamp(2p − 1). A seek (0x6C01A0 → 0x8D5880) takes
  a fraction of the animation's active range. A play sets that range (0x8D5D00); without one it is
  the whole animation (0x8D61CE). The set-up 0x6B48D0 plays `start` (0.6667 s) for `car` and both
  bars. The bars' keys end at 0.3333 s, so a bar is full at half the value. The max markers get no
  play and are 0.3333 s long, so their seek at twice the value (0xCB8DA4) puts them at the bar's
  tip [D]. A seek above 1 does nothing (0x8D5880), so a marker in the original can stop short of a
  full bar; the port clamps it to the end [AUTHORED]. A side swap after a value above
  0.25 resets `meter_max_left/right` (0x6B4AA0), as does a new combo. The port applies the 0.3 at
  a 60 Hz reference, 1 − 0.7^(60·dt), so the meter does not depend on the frame rate [I]. The
  max markers (0x6B4C80/0x6B4B90) rise with the highest bar only while a combo runs, and after a
  side swap they rest until the next combo.
- The meter shows only in Mounted views, the bumper and the bonnet [D, V] (F1987): 0x6A6330 shows it
  each frame while the current view's class (+0x6C) is 1 and hides it otherwise, whatever the car
  does. In the chase and cockpit views the original has no
  meter; in the chase view that is also seen during a slide that counts.
- Points box (`object/points_main=points`, bind 0x6BB650) [D]: titles get `osd_points`, the
  total starts at "0" and `points_anim` plays `out`. A new combo plays `in`, hides
  `multiplier_bag` and writes "X1"; each multiplier change writes "X%d" into `multiplier_text`
  (0x6B4860). A bank writes the banked total with the locale's digit grouping (0x6B4700,
  0x6A63B0) into `points_total` and its echo and plays `multiplier_bag` `on` (0x6B4570); a fail
  plays `points_anim` `fail` (0x6B4680). The original also counts the shown value up to the combo
  points (+0x2F8..+0x304); that tick is not traced and the port writes the total at the bank.
- Combo panel (`object/driftcombo_main=drift_combo`, the `drifteffect` attach, vtable 0xCEBF3C,
  bind 0x6B5650, update 0x6B9640) [D]:
  - open (0x6B9730) when the combo multiplier (+0x18) becomes non-zero: the slots reset and
    `driftcombo_anim` plays `on`;
  - multiplier 2..99 (0x6B6040): the two slots `multiplier_1/2` alternate, the old one plays
    `off`, the new one gets the digits and plays `on`;
  - digits (0x6A76E0, the `combodigit` attach): below 10 the double stash (an "X" glyph and one
    digit) shows and the treble stash hides, from 10 the reverse (tens and units). A digit is not
    text: each `text_single`/`text_echo` glyph is a strip of ten, and the attach (vtable 0xCEC06C,
    create 0x6A7AF0, parameter names `scrollX`, `scrollY` bound by 0x69FF10) sets the node's own
    `scrollY` to digit·0.1·0.91 (0x6A7AC0 → 0x8CEBC0). The port adds `Osd::scroll_y`, a per-node
    copy of the scene material that keeps following its animated values;
  - drift type (0x6B5C60): when the rating (+0x20) changes to r > 0 the name of rating r−1 goes
    into the other of `drift_type_1/2` (text and echo) with `off`/`on`; while r ≠ 0 the current
    drift points (+0x10) show as "%d" in `points_text` (0x6C1B70);
  - ring (0x6B99D0, 0x6B5EF0): f = combo timer / wait (0x63C580). Full while drifting; below 1 one
    of the eight `timer_a/b` segments goes `off` every wait/8 s, from 8 down to 1, so ceil(8f) stay
    lit. f reaching 0 banks (0x6B9850): the slots play `off`, the panel exits and hides after
    2 s. A fail (+0x4C) plays `drop` (0x6B9910), also hidden after 2 s;
  - close-drift bonus (0x6B5D10): when a close drift ends, `bonus` (under `redflag`) shows the
    bonus "%d" or `osd_perfect` for a zero distance and plays `bonus`; after 1 s `bonus_off`.
- Ring shake [D]: the shaker attach (constructor 0x6ACAB0: amplitude +0xEC = 8.0, threshold
  +0xF0 = 0.5, generator seed 0x5A5AA5A5) offsets the ring by a random step each frame while
  f < 0.5 (0x6A77E0; generator x = x·0x41C64E6D + 0x40584C0F) and puts it back at rest when f
  rises again or the ring banks (stop 0x6A72D0). Port: `drift_osd` `shake`/`stop_shake`, the offset
  through `osd_scene::Osd::offset`.
- Points roll-up [D: vtable 0xCECBF0 group {0x7157D0, update 0x6B8C50, reset 0x6B8CE0}]: the
  update calls the mode functions (0x6B4410, 0x6B44C0, 0x6B4570, 0x6B4680), then the tick
  0x6B4790(dt): shown = from + (to − from)·t, t += dt, and at t ≥ 1 (0xCAF888) shown = to. The
  grouped text (0x6A63B0) goes to `numbers` and `points_total_echo`; a new total (0x6B4700) starts
  a new roll from the shown value; the resets 0x6B8C10 and 0x6B8CE0 roll back to 0. Port:
  `drift_osd` `roll`, one second per roll.
- `drift_message` [V, F1338]: the element class (constructor 0x6A83D0,
  size 0x1B0) binds in 0x6A8620 `drift_message_text.rd4text` (+0x170; sceneconfig.xml's alias of the node `message_text`) and the pills
  `message_pill_middle/left/right.tag` (+0x174, +0x178, +0x17C). The OSD manager binds
  `object/drift_message=drift_message.driftMessage` (0xCECD10) in 0x6B0540 into its +0x228. The only
  feeder found is the race start/reset 0x6BD480, which calls 0x6B6DA0(5.0): when the format
  (+0x268→+0x5C) is 2, 3 or 4 (a drift format), the car's drift counters (+0x264→+0x22F0, +0x104 +
  +0x108 + +0x10C) are all zero and +0x2AC→+0x655 is clear, it shows `osd_drift_handbrake`
  (0xCED4F4) for 5 s through 0x6BF830; otherwise it hides the element (0x6C1380). So the element is
  a 5 s start hint in drift events before the first drift.
  Timing [D]: the HUD start 0x6B6EC0 (called by the pan to the vehicle, 0x582340, at the HUD cue)
  sets the manager's active flag +0x2A8 through 0x6B6CE0; the manager's update 0x6BF070 then calls
  0x6BD480 once per pending reset (bit 0 of +0x218). The element's show handler 0x6A87E0 sets the
  text, seeks the element's animation to text width / box width (so the pill stretches to the text)
  and starts the update 0x6A8470: 1 s fade in, 5 s hold, 1 s fade out, applied to the
  `alphaScaler` of the text and the three pill pieces, then hidden.
  Port (F1678): `race_osd::drift_message`. The hint starts with the first HUD frame of
  each attempt that no loading screen covers [I: same moment as the original's HUD start] when the player has no scored drift.
  Window check: `hud_window_check.py --expect-drift-hint` with a drift settings file.
- Battle position multiplier: no writer or text was found beyond the scorer's battle flag
  (format 2, DISCIPLINES.md §7); the port's combo panel shows the combo multiplier only.

### 6.6 Original post-race art (row 69)

Static research only (F782). Sources: `system/states.bin` and `system/flow.bin` decoded with
`tools/validate_binxml.py`'s decoder (private copies `local/postrace/states.xml`, `flow.xml`),
`frontend/fePersistentDatabase.pssg`, `postprocess/effects.xml`.

Screens and their glyphs [D, states.bin]:

| Screen id | Class | Glyph |
|---|---|---|
| `post_race_stats_free_race` (and `_touge`, `_do_timetrial`, `_do_speedtest`, `_drift_*`) | `ScreenPostRaceStats` | `post_race_stats` |
| `post_race_results_generic` (and `_dd`, `_lemans`, `_drift`, `_touge_*`) | `ScreenPostRaceResults*` | `leaderboards` |
| `post_race_drift_scoreboard` | `ScreenPostRaceDriftScoreboard` | `drift_scoreboard` |
| `post_race_menu` | `ScreenPostRacePlaceholder` | `menu` |

- The glyph roots live in `frontend/fePersistentDatabase.pssg` (raw name counts: `post_race_stats`
  198, `leaderboards` 117, `drift_scoreboard` 90) [D]; `feNonPersistentDatabase.pssg` and
  `fe_DLC_0.pssg` reuse the `leaderboards` name for their own screens.
- The results screen is a `RaceResultsAnimatedList` (axis y, 12 rows, cursor `cursor`), the pills
  `pills.0..3` (Continue, View Replay, Exit, Restart Race, text glyph `pill_header`), and the texts
  `title_1` and `table_title`; `animSpeed` 0.5 [D].
- The stats screen lists `stat` items (free race: `position`, `fastest_lap`) and plays
  `second_replay_cam="replay_roof1"` behind it [D].
- Behind the screens [D]: the post effect goes to `fepause_final` (effects.xml id 17), the same
  effect as the pause menu's. The statistics and the results set it at once (`flow.bin`
  `c_post_stats_increase_blur` and `c_post_results_increase_blur`: state `post_race_blur_instant`);
  `post_race_increase_blur` takes 2.0 s. The port does the same (`PostRace::board_effect`);
  `results_screen_camera_instant` moves the camera 1000 back and 215 up (`StatePostRaceMoveCamera`,
  `post_race_stats_cam`); the stats screen runs the `stats_funky_camera` (`replay_roof2`, `timeDelay` 4 s,
  `fade_on_time` 3 s): a hidden view of the player car, not a replay (Stats cameras below).

Blockers for a port [V/D]:
- Fixed in this change: the OSD reader (`grid_formats::osd::read_scene`) used to stop on
  `fePersistentDatabase.pssg` at 0xCEA16, a `uint_color_argb` vertex stream. It now decodes every
  colour stream into `Mesh::colors_argb` (one ARGB word per vertex, the shared `mesh::color_words`
  decoder; a count that does not match the positions is an error). All three front-end packages
  read [V]: fePersistentDatabase 2014 nodes, 920 meshes, 19 coloured; feNonPersistentDatabase 96
  coloured; fe_DLC_0 2 coloured.
- feNonPersistentDatabase's animations also bind 284 channels in another package, for example
  `channel="fePersistentDatabase.pssg#DiffuseColour!2"` on `matinst=pill_basic#DiffuseColour`
  (DiffuseColour 98, RampMin 96, Alpha 47, GlowAmount 42, SpecularLevel 1; all into
  fePersistentDatabase) [V]. The reader keeps them as `Animation::external` instead of failing; the
  other two packages have none. Its cameras also animate a `lookAt` semantic (the channel names the
  camera and its `#target=` node, e.g. `#camera=zone_01-04#target=zone_01-04`); the reader keeps
  it as `Semantic::LookAt`. All three packages read in full [V]: fePersistentDatabase 2014 nodes,
  feNonPersistentDatabase 2478 nodes (775 meshes), fe_DLC_0 1052 nodes (350 meshes).
- The front-end glyphs use another shader family [D, effect names in the files]:
  `fePersistentDatabase.pssg` references `fe3d_generic` (66), `feov_colour` (26),
  `fe3d_genericGMPD` (24), `fe3d_genericGD`, `fe3d_ramp`, `fe3d_genericGPD`, `fe3d_genericI`,
  `fe3d_tracksurface`, `fe3d_particle`, `fe3d_video` …, mapped to instanced `fei3d_*` effects by
  `frontend/fe_shadersetup.xml` (parameters `DiffuseColour`, `Alpha`, `GlowAmount`, `Scale`,
  `RampMin/Max`). `Osd/dial2.pssg` uses only `osd3d_*`/`osd2d_font`, which `osd.wgsl` implements.
  The port has no `fe3d_*` shader yet (the loading world, F773, waits for the same renderer).
- The post-race cutscene needs an AI RaceOver cruise (above).

Glyph trees [V, dumped with the reader: `GRID_OSD_DUMP=1` on the ignored test
`front_end_scenes_read_their_vertex_colours`; private copy `local/postrace/glyph-trees.txt`]:
- A glyph is defined once under a root node `<glyph>_root`; a node `kind/glyph=instance` (kinds
  `screen`, `gadget`, `object`, `component`, `kitpart`, …; e.g. `gadget/list_items=0`) instances it.
  Most have no children in the file; 8 instances of the two front-end databases have some beside
  their glyph (texts on a plate, cases on a slate), and none repeats a node of the glyph [D]. Drawing a screen means grafting the glyph's `_root` subtree under
  each instance, recursively [I: the grafting is inferred from the names and the empty instance
  nodes; the original's instancing code is not traced].
- `leaderboards_root` (the results screen; the same tree in fe_DLC_0): 19 nodes, 7 meshes, effects
  `fe3d_generic` 3, `fe3d_genericGD` 3, `fe3d_genericGPD` 1; texts `title_0`, `title_1`,
  `table_title`, `timer`; instances `gadget/list_items` ×2, `gadget/list_titles`,
  `object/leaderboard_bg`, `object/h_pill_group`.
- `post_race_stats_root`: 4 nodes, only the instances `component/post_race_stats_chunky` and
  `component/post_race_stats_normal` ×2.
- `drift_scoreboard_root`: 21 nodes, 7 meshes (`fe3d_genericGD` 5, `fe3d_genericGPD` 2), instances
  `gadget/drift_list_items` ×2, `gadget/drift_list_titles`, `component/drift_cursor_half` ×6,
  `component/drift_cursor_total`, `object/h_pill_group`.
- The instances `screen/post_race_stats` and `screen/pause_leaderboards` sit in `pause_root`
  (`helper=anim!3`), the pause menu's tree.

Grafting, ported (`grid_formats::osd_glyph`, F787): `expand(scenes, scene, root)` walks the tree
below `root` and, at every instance, walks its glyph's definition under the instance's world
matrix, after the instance's own children if it has any (F1974). The definition is looked up in the instancing package first, then in the other loaded
packages; the definition root's own transform is not applied (identity in every traced glyph [I]);
an instance whose glyph is undefined, or that would graft a glyph into itself, stays a leaf; at
most `MAX_DEPTH` = 16 nested instances. Each placed node carries its package, index, world matrix
and instance depth. With all three front-end packages loaded [V, ignored test
`post_race_glyphs_expand_through_the_front_end_packages`], every instance below the post-race
roots resolves:

| root | placed nodes | own meshes | grafted meshes | deepest |
|---|---|---|---|---|
| `leaderboards_root` | 471 | 7 | 319 | 3 |
| `post_race_stats_root` | 22 | 0 | 9 | 1 |
| `drift_scoreboard_root` | 77 | 7 | 40 | 2 |
| `loading_root` (front-end's loading world) | 3779 | not counted | 2434 | not counted |

`loading_root` holds 743 instances, so the loading world, which draws only the nodes stored below
its root (grid-app `fe_world`), lacks the grafted meshes; switching `fe_world` to `expand` is the
front-end session's call (told 2026-11-10).

Next steps: the results screen needs the `fe3d_generic`/`GD`/`GPD` materials (`fe_world` has only the
unlit `fe3d_tracksurface` term), the camera that views `pause_root`'s screens, and its own
`osd_scene`-style driver for the rows, pills and texts. The front-end session ports the pause art
but builds neither the grafting nor these materials (their reply, 2026-11-10).

### 6.7 Front-end materials and the results art (row 69)

Static research and port (F810). The results screen now draws the original's art: the
`screen/pause_leaderboards` glyph of `fePersistentDatabase.pssg`, its glyphs grafted in (§6.6), seen
through the `pause_root` camera, lit by the shared front-end materials and filled from the post-race
results view. Ported in grid-app `fe3d` (materials, shared) and `results_art` (the screen).

Front-end materials (`fe3d`, shared by every screen that draws front-end package nodes) [D]:
- Families by effect name: `fe3d_generic`, `fe3d_genericGD`, `fe3d_genericGPD`, `fe3d_genericI`,
  `fe3d_genericGMPD`; the arithmetic follows the in-game `feig3d_*` programs of `shaderpack.pssg`,
  with the instance streams of `frontend/fe_shadersetup.xml` (`DiffuseColour`, `Alpha`,
  `GlowAmount`). Textures hold raw (gamma-space) values (`Rgba8Unorm`); the shader converts only its
  result for the target.
- [D] Pass states in `shaderpack.pssg`: every `fei3d_*`, `feig3d_*` and `feigd3d_*` generic pass tests
  depth (`LEQUAL`), writes it and culls `CW`; `feir3d_*` (garage) culls nothing. In the
  port the boards after a race, the loading tables and facts and every solid letter use these states
  (`Fe3dMaterial::solid`); a piece with `TwoSided` keeps both sides. The layers of the boards are only the order of
  blending. The plates of the garage menus and the livery page still draw without depth (row 723).
- Lighting comes from `frontend/fe_paramcontrol.xml`, read as `FE::MaterialLibrary` does: zones
  0x4D04B0, values 0x4D6EE0, defaults 0x4CFA70 (used for every value a zone leaves out), zone change
  ease 0x4D0100, constant registration 0x4D0960. The global constants are built as 0x4DFC00 does,
  with the light directions of 0x4CFE40 and the glow pulse. The results screens use group `ingame`,
  zone `leaderboards`; the stats screen eases to zone `default` (Stats cameras below).
- [I] A zero-extent bounds axis adds nothing to the glow falloff (the original divides by zero);
  no screen-space shadow mask (the zone's third light is black).
- Reflection cubes [I]: the `TR1` slot takes a cube; the writer of the original's front-end
  reflection cube was not found (0x4E2750, the front-end render setup, registers the reflection
  slots; 0x497E70 finds or creates a texture-name slot). The port uses `env_soft`/`env_sharp` of
  `Osd/dial2.pssg` as a stand-in.

Text layouts [D]: `FETEXTLAYOUT` nodes give each text node its font, height, alignment, wrapping,
tracking and case; the enums are numbered as the original's style parsers do (0x47A4F0 horizontal
alignment, 0x47A5B0 vertical alignment, 0x47A660 wrapping, 0x47A800 case). Read into
`grid_formats::osd::Node::text` (`TextLayout`); `Mesh::texcoord1` keeps a second UV stream.

One function builds the texts of every screen, `osd_scene::text_mesh`, as the original's one builder
does (0x4A31C0, with 0xA88C70, 0xA89600, 0xA890A0 and 0xA889A0) [D]:
- `height` is the em, not the line from the lowest to the highest letter; `tracking` is a length in
  the node's units, not a share of the em.
- Vertical alignment 1 stands the baseline on the lower edge of the box, 0 hangs the font's ascender
  from the upper edge, 2 centres the part from the baseline to the ascender. The descender plays no
  part.
- The glyphs' z is scaled by `depth` instead of `height`, and each letter moves forward by its own
  thickness: its back stands on the node's plane. With `depth` 0 the z is left as the font has it
  and nothing moves.
- Wrapping 2 (`clampwidth`) squeezes only the width of a line that is too long, 3 (`clampuniform`)
  makes the whole line smaller, its depth too.
Until December 2026 the port took `height` for the whole line (both fonts came out 1.2 times too
small), `tracking` for a share, and stood the descender on the box's edge.

The camera [D/I]: `pause_root` holds the camera `camera=camera1` and its `target=camera1`; the
package's `Anim!96` flies both between the pause screens (the loader 0x58B380 and update 0x583E10
of the pause world; 0x5A5630 builds `MovePauseWorldToCamera`, dispatched by 0x4ED780; 0x4DCDF0
applies the race camera matrix to the helper). On the results and the drift scoreboard the animation
stands at the end of `chase_close_back_43`, t = 6.333 s ("The board's size" below). Other three-key
animations that start at a node's saved translation are read as slides; their middle key is the
on-screen place.

Rows [D]: the row filler 0x54D270 instances one row glyph per entry (`list.%d`, state `player`,
`friends` or `deactivate`). The port [I]:
- Twelve visible rows (`RaceResultsAnimatedList`, §6.6), the window centred on the player; row
  `gadget/list_items=0` repeated at the pitch between `list_items=0` and `=1`.
- Text node names pick the column: `position`, `driver`, `time`/`score`, `car`, then the fourth
  column `team`, `class` or `points` by race kind, and `difference` only for the touge's second run.
- The player's row shows the row cursor pill; never drawn: the race timer, the row arrows and
  flags, the frame of a list that does not scroll.
- Titles: `title_1` is the view's title; `table_title` is the table heading.

Drawing [I]: the art is rendered on its own layer (24) by a camera into an image, shown under a 50 %
dim over the race; the post-race panel keeps only its pills (Continue, View Replay, Exit, Restart)
at the screen's foot while the art is shown, and falls back to the full text panel while the
packages load or when they fail to read.

Textures [O]: the screen's pattern, dirt and icon textures live in `frontend/b_persistent.pssg` as
`dxt3` (BC2: 8 bytes of explicit 4-bit alpha, then a four-colour BC1 block). The shared texture
reader (grid-formats `texture`) reads them as `Format::Bc2` (DDS FourCC `DXT3`) and every RGBA8
decode path (`texture_upload::decode_format_levels`, the BC fallback) decodes them, so any package
that ships `dxt3` loads through the same path; before, the bundle failed to read.

Checks: `tools/results_window_check.py` runs a 1-lap autopilot race in a real window and saves the
results screen (`[diagnostics] results_shot = S`, GRID_RESULTS_SHOT).
`GRID_RESULTS_SHOT_SCREEN=results`, `stats`, `scoreboard` or `wreck` selects the board to capture.
Without it, the timer starts on the first board. Switching or hiding the board resets the
timer. The screenshot waits for the selected board to be drawn and the fade to clear.
`results_art_off` (GRID_RESULTS_ART_OFF=1)
is experimental: it keeps the plain panel, for the "before" side of a matched pair only.

Drift scoreboard (F823). The drift scoreboard (`screen/drift_scoreboard`, §6.6) draws through
the same path: `results_art::Screen` names the screen and a `Def` row holds what differs, so a
further screen is one more row [D unless marked]:
- rows `gadget/drift_list_items=N`, header `gadget/drift_list_titles=drift_titles`; [I] seven
  visible rows (row 7 would cover the total: rows 8 apart from y 36, the total at −20);
- both lists' content objects (`null=online_leaderboard`, `null=event_standings`) carry the list in
  every race kind; title `title_01` (`drift_scoreboard_screen_title`); 0x52E160 binds `title_00` to
  the driver's name and `table_title` to Race Day or the event's name (`cpodium_h2h_title` in a
  head to head) [D];
- the statistics: each `component/drift_cursor_half=ID` or `drift_cursor_total=ID` glyph holds one
  drift statistic by its states.xml item id (`post_race::DRIFT_STATS`: drift_speed, drift_time,
  drift_score, avg_speed, avg_dist, avg_angle, total); `drift_type`/`total` take the label and
  `score` the value;
- the columns `drift_type` (the view's first table column, the drift type) and `amount`/`drift_amount`
  (the second, the count);
- the pills: the strip below (F825), as on the results screen.
- the values: whole speeds and distances with their unit (`mph` and `feet_short`, or `kph` and
  `meters_short`), the time as `00:00.00`, the angle with one decimal and `angle_in_degrees_unit` [M].
The camera follows the board: each screen keeps its own pose, field of view and clip planes, and the
render camera takes them when the board changes. The scoreboard stands at the same key and under the
same lens as the results ("The board's size" below); until 26 December 2026 the port drew it a third
too large. The race
behind it is not dimmed, and it has the bars and a Select hint. The original shows it before the
results in Drift Battle and alone in Drift GP. `tools/results_window_check.py --discipline
drift_battle` shoots it.

In and out (F822) [D unless marked]. A front-end animation's `USERDATA` object is an
`FEANIMDATA` (`defaultFrame`, `firstchild`); its events are `FEEVENT`s chained by `nextevent`
(reader 0x4B4FE0: `nickname`, `durationOverride`, `durationIntan`, `durationOuttan`, `firstchild`),
each a chain of steps: `FEEVENTGOTO` (0x4BA0E0, `frame`), `FEEVENTPLAYTO` (0x4BA150, `frame`) and
`FEEVENTTRIGGER` (0x4BA070, `nickname`). Absent or empty attributes read 0. All events lie flat in
the package's LIBRARY, and many `FEANIMDATA` end in one shared tail (podium, region, medal, ko_tree
and the row states `player`/`friends`/`activate`/`deactivate`); a lookup by nickname takes the first
(0x478990). Advance 0x485790: with `durationOverride` D > 0 the whole event lasts D seconds, the
natural length F (0x4855F0) sums the child budgets (bare PLAYTO uses the absolute key span), u = t/D,
and the budget F·h(u) runs the steps in order, h(u) = (a+b−2)u³ + (3−2a−b)u² + a·u with a, b the
in and out tangents [V for the polynomial, F1032]. D below 0 drains the command immediately;
0 uses the natural length [V, F1033]. A timed child, including `FEPLAYTOTRIGGERS` or an inline
`FEEVENT`, runs on its own clock. `Event::sample` returns cue payloads with the key;
`Event::at` exposes the cue names to existing loading and results callers (F1055).

The results and drift screens slide with `Anim!2` (`femad1332`, fePersistentDatabase): translation
X of `helper=anim` −180 at frame 0, 0 at 1, 150 at 2. `enter` (0.4 s, tangents 1/0): GOTO 0, PLAYTO
0.8333, `complete`, PLAYTO 1, so it comes in from the left at full speed and eases out; `exit`
(0.4 s, 0/1): `complete`, PLAYTO 2, easing out to the right. The flow 0x4A6670 runs the leaving
screen's `exit` and waits for it before the next screen's `enter`. The port finds, for every drawn
item, every node (itself and its ancestors) with a translation channel in an animation of its
own with `enter` or `exit` (not the camera-pose animation): `results_art::Motion`. Their moves add
up, which is exact for translations (they leave the linear part of the world matrices alone). Each
moves its subtree by the channel's change from the frame the screen rests at, not to the absolute
key, because some nodes rest a little away from their held key (the table title at x 0.76 against
the key's 0.6) [I]. The rest frame is the slide key the layout uses (F810), else where an `enter`
with GOTO or PLAYTO steps leaves the animation, else the key nearest the saved pose [I]. On the
results screen: `Anim!2` (`helper=anim`) slides the whole board in and out; `Anim!110`
(`text=table_title`, `stacker_top=list`) has an instant `enter` (GOTO 1) and an `exit` that adds a
second push to the right (GOTO 1, PLAYTO 1.5, `complete`, PLAYTO 2); `Anim!59` (`text=team`, four
instances) has an instant `enter` (`complete` only) and the same `exit`. When a board
first shows, its screen plays `enter`; when it changes screen (drift scoreboard → results), the
drawn screen plays `exit`, then the new one `enter`. [I] When the board is taken away (the player
continues), the art hides at once; `exitback`, `enterback` and `exitzone` (only on the BACK links)
are not played. `results_art enter screen=X seconds=S done` is printed when the slide-in ends;
`tools/results_window_check.py` requires it.

Pills (F825) [D unless marked]. Both screens' foot holds `object/h_pill_group` → `stacker_left=pill_stack`,
a `GlyphStackerLeft` (type registry 0x4B09B0, factory 0x4C5300, vtable 0xCBE810) of two pill
templates `h_pill=0` (x 0) and `h_pill=1` (x 2.0). Each pill is a stacker `pill_build` of a left cap,
a `scaler_x=pill_middle` and a right cap; the scaler (`GlyphScalerX`, factory 0x4C17C0, vtable
0xCBD2A0, x axis only) holds the `scalee` mesh and the label `text=pill_header`.
- Stacker load 0x4AA580: children sorted by position (pos 0x470FA0 = bound min on the axis, size
  0x4710B0 = max − min); start = the first child's pos; each child keeps the gap
  next pos − pos − size, the last none. Game data: `pill_stack` start −0.0006, gap 0.4212;
  `pill_build` gaps 0, −0.02, 0.
- Re-flow 0x498DF0 (vtable slot 14; slot 16 0x498DC0 clears the gaps): cursor = start; each visible
  child is moved (0x4879B0) so its pos is the cursor, then cursor += size + gap.
- SetSize (message 0xDAAD44, vtable 0xCB97B4; handler 0x4ACEB0 → 0x4AA940): children 0..n−1 shown,
  the rest hidden; while fewer than n, 0x4AA7F0 clones the last and names it by its index; a clone
  keeps the template's 0 → 1 gap. Then the stacker re-flows.
- Scaler update 0x48C090 (load 0x4A7CA0, margins 0x482430, none authored in `frontend/` [O]):
  B = the span of the scaler's visible children other than the scalee, S = the scalee's own span
  (0x4822B0); scale = |B| / |S|, and the scalee's local is T(B.min − S.min·scale, saved y, z) · diag(scale, 1, 1).
  So the middle stretches over its label, and the right cap follows in the re-flow.
The port (`results_art::Strip`, any `stacker_left` whose children are numbered templates, with nested
stackers and scalers) lays the pills out for the board's labels: `post_race::View::buttons` (the
panel's pill texts), each label's width from its font (`osd_scene::text_span`). Template j draws pill j;
the last template also draws every clone after it (up to `MAX_PILLS` = 4: `post_race_results_generic`'s
itemflow `pills.0 .. pills.3` [D]; [I] the post-race sender of SetSize was not found, so the count is
the panel's). An empty label shows no pill. Pill colour: the cursor's pill takes the material state after
the `activate` event, the others `deactivate` (`results_art::event_values`: each material's values
when the shortest animation with that event ends; `pill_glow_txtrd_2` lights (1.0, 0.79, 0) with glow
0.2 against 0.1; the label `text_pill_optiontitles` 0.1 against 0.83). The panel keeps its pills only
for the Exit/Restart confirmations. The strip's world turns +90° about x (×4), and the pill meshes and
`pill_header`'s text box (bounds [0, 0, −1.15, 0.6, 0, 0]) lie in its local x–z plane [O]; a text box with
no y extent but a z extent lays its glyphs in that plane, line advance along −z
(`osd_scene::text_mesh`) [I], so the labels face the camera like the meshes. Tests: `stackers_keep_their_load_gaps`,
`pills_reflow_around_their_labels`, `post_race_pills_fit_the_strip`, game data `pill_strips_lay_out`.

Stats screen (F826) [D unless marked]. `ScreenPostRaceStats`: factory 0xC71E70, vtable
0xCD3078; load 0x5552B0, enter 0x542560, exit 0x51D820, message handler 0x5426F0, trigger handler
0x51D940 (vtable slot 34), camera state 0x537170.
- Enter 0x542560 sends `update_stats_lighting` (a lighting zone change, Stats cameras below), sets +0x1CA = 1 (the big first page) and calls the
  presenter. With a single stat (the stat vector holds one stat and a null) +0x1CA = 0. When +0x1C9
  is set the cursor starts on the last stat with no big page [I: what sets +0x1C9 was not traced].
- Presenter 0x53D460 clears `chunky.6.6`/`5.5`/`4.4` and `norm_01.1.1`/`2.2`/`3.3`, dispatches on
  the stat id at the cursor (1 position 0x537270, 2 0x51D9F0, 3 0x51DB70, 4 0x51DD30, 5 0x51DEF0,
  6 fastest lap 0x51E0D0, 7 0x51E2C0, 8 0x51E660, 9 drift total 0x51E4A0, 10 0x51E7E0), then
  advances the cursor and sets +0x230 (send the pause) and clears +0x1A8 (pause done).
- Each filler writes title, value and detail to `chunky.6.6`, `.5.5`, `.4.4` on the big page and to
  `norm_01.1.1`, `.2.2`, `.3.3` otherwise. Position: `post_race_stats_position_title`, the position
  as a number (0x4707C0), an empty detail; the winner and podium titles of the language file are
  not referenced by this code. Fastest lap: `post_race_stats_fastest_lap_title`, the lap time,
  `post_race_stats_fastest_lap_details` with [LAPNO] (or a ghost-car text). Drift total:
  `post_race_stats_drift_total_title`, the total, `post_race_stats_best_combo_single`/`_multiple`
  with [AMOUNT]. The language texts read "Best Combo: [AMOUNT] Points" and "Best Combo: 1 Point",
  so [AMOUNT] is the best combo's score (0x4D17D0 [I: not decompiled]).
- Handler 0x5426F0: while +0x230 is set it sends `per_set_pause`. That event of the screen's
  FEANIMDATA is a nested FEEVENT with durationOverride 2 s and no steps, then the trigger
  `pausecomplete`, which 0x51D940 turns into +0x1A8 = 1. On the cue after the big page it clears
  +0x1CA and presents the next stat (after a replay camera switch when 0x9EE380(0) holds [I]); on a
  later cue it leaves (Transition) unless `pause_on_final` (+0x1C8). Select (0x25) leaves at once.
- So a free race shows the big position page 2 s, the normal fastest-lap page 2 s, then the
  results; a drift event shows the normal drift-total page 2 s. `norm_02` is never written.
The port: `post_race::PostRace::on_stats_time` pages every `STAT_PAUSE` (2 s) and the stage leaves
after the last page or on select; `View::stat` holds the page (`StatPage`: big, three lines); the
art's third screen (`results_art::Screen::Stats`, `screen/post_race_stats`, `norm_02` hidden)
draws `Field::Line` k on the glyphs of its page (`Gate::page`). The panel keeps its Continue hint
over the art (the stats screen has no pills).

- Camera: `pause_root`'s `Anim!96` event `post_race_stats_cam` is [setcamera, Goto 1.333,
  complete]; `Def::camera_event` names it and the pose is camera1 at that frame (the screen at
  x -33, z -55 from the camera, left of the view's centre). The node `post_race_stats_cam` of
  `in_game_cameras_root` is a world-space track camera (x -44224 to -45205 in `Anim!176`), not the
  art's camera.
- The stat glyphs' nulls are saved parked at z -2040 (`chunky`) and -2015 (`normal`); `Anim!109`
  and `Anim!108` slide them in three keys (parked 0 s, on 3 s at z -40/-15, off upwards 4 s). The
  art's slide lookup (`slide`, the middle key when the first is the saved translation [I]) now
  tries every translation channel of a node: the first one found was the two-key `explode` of
  `Anim!79`, which left the glyphs parked out of view. Both slides' FEANIMDATA (femad1221,
  femad1204) have defaultFrame 3 (the "on" key) and no events of their own, so the screen has no
  `enter`/`exit` slide in the port and appears at once. F1032 confirmed that the presenter's trailing
  `release_counted_reference` (0x559FA0) is an atomic reference release rather than a slide dispatch.
- No per-page slide (F1094). The presenter 0x53D460 and its callees send only text messages
  (vtable 0xCB9710, built by 0x476100) to the glyphs; the one Play message (vtable 0xCB969C) the
  screen sends is the handler's `per_set_pause`. Plays are matched by event name (0x478990, the
  first FEEVENT of that name in the FEANIMDATA's chain wins), and the chains of `Anim!109` and
  `Anim!108` hold only the shared generic tail (from `feaeg32`), with no `per_set_pause`, `enter`,
  `exit` or `between_set_pause`. So nothing plays the 0 → 3 → 4 s keys while the screen runs and
  the glyphs rest on defaultFrame 3, the "on" key the port draws [D: data and decompile; I: the
  name match covers every Play the screen sends]. Backlog row 162's slide was an interpretation
  of the three keys. Game-data test `stats_glyphs_rest_on_their_default_frame`.
- Grouping (F1094): the drift-total filler 0x51E4A0 formats the total (0x4D1720, +0x130) and
  [AMOUNT] (0x4D17D0, the best combo, +0xEC) through the same number formatter 0x4E3660, which
  groups thousands with the currency separator (0x4DF2F0: comma for dollars and pounds, dot for
  euros and yen). The port groups the total like the detail (`drift_event::grouped`, comma).
Tests: `stats_pages_time_out_into_the_results`, `stats_lines_fill_their_page`, game data
`stats_screen_lays_out`, `stats_glyphs_rest_on_their_default_frame`.

Stats cameras (row 162, ported) [D unless marked]. The "replay cameras" are not a replay: they are
hidden views of the player car's own `cars/<id>/cameras.xml` (all 44 files carry `replay_roof1`
and `replay_roof2`), applied to the live car, which the camera manager frames every frame like
the others (0x82C550).
- Flow: in `f_post` (and the `c_`/`t_` copies) the node `*_post_stats_funky_camera`, state
  `stats_funky_camera` (`StatePostRaceSetReplayCamera`, `camera_name="replay_roof2"`,
  `timeDelay` 4.0, `fade_on_time` 3.0, `only_if_headcam` false), is the parent of the stats
  decision maker, the stats looper and every stats screen (flow.xml nesting: a parent stays active
  while its children run). The results screens lie outside it, so leaving to Results exits it.
- Enter 0x584810: Look and Change View off (0x7EE8F0(0, −1)); the local human car (0x9EE380(0));
  the current view saved (+0x50 = 0x823360 of the current camera's name); `camera_name` looked up
  (+0x54, 0x823360); the view blend off (0x7F6E20(0)); the view entry fetched (0x823570, the camera
  manager's list, stride 0x270, an out-of-range index gives the default entry at +0x140); its time
  kept at +0x94 (0.05 s when negative); flag +0x100 set; the view applied (0x82CFB0).
- Exit 0x5849F0: the time restored from +0x94, the saved view re-applied (0x82CFB0(+0x50)), the
  blend on (0x7F6E10(1)), +0x100 cleared, Look and Change View on (0x7EE8F0(1, −1)).
- The screen's switch (0x5426F0 LAB_00542836, F1338): on the cue after the big page (+0x1CA, set
  only with more than one stat) it applies its `second_replay_cam` (+0x1F0; `replay_roof1` on every
  `ScreenPostRaceStats`) the same way, then presents the next stat.
- Port: `post_race::StatsCamera` (`post_race/stats_camera.rs`) reads both names from `states.bin`
  and, from `drive_present`, cuts to `replay_roof2` when the stage enters Stats, to the screen's
  `replay_roof1` after the big page (free race; a drift event's single page keeps `replay_roof2`),
  and back to the saved view when the stage leaves Stats; while it holds the view, Look, Look Back
  and Change View are off. `Cameras::cut_to` is 0x823360 + 0x82CFB0 with the blend off: it takes a
  hidden view, and a car without the view keeps its own [I: the original would show the manager's
  default entry]. Tests: `stats_cameras_cut_to_the_roof_views_and_back`,
  `a_single_stat_screen_keeps_the_funky_camera`, `a_car_without_the_view_keeps_its_own`, game data
  `stats_cameras_load_from_the_states_file`.
- `timeDelay` and `fade_on_time` (F1379): the funky camera's class
  (vtable 0xCDB624, constructor 0x5AA5C0, loader 0x58B990, update 0x57D790 = the base update only)
  reads only `camera_name` (+0x54). `timeDelay` is read by the base loader 0x479EC0 (+0x38); the
  base update 0x479FA0 adds the frame time to +0x34 and the query 0x479FF0 answers `NEXT` once
  +0x34 reaches it [D]. The flow nodes `*_post_stats_funky_camera` have no links and hold the stats
  screens as children, so that answer moves nothing and the view holds until the stats end [D
  flow.bin; I how the flow treats an answer without a link: loader 0x4B0ED0 and link adder 0x4ADAC0
  not traced]. `fade_on_time` is read only by `StatePostRaceDetachCamera` (vtable 0xCD99DC, loader
  0x57D710 to +0x54, enter 0x57D6C0, update 0x57D740 requesting a fade, 0x476890(1, 0) [I], once
  its elapsed time +0x50 passes it), a state no flow node uses [D]. Neither changes the port. Test:
  `the_funky_camera_holds_past_its_time_delay`.
- `update_stats_lighting` (same entry): a front-end event of `fePersistentDatabase.pssg`
  (`feaeg920`) with one trigger `material`, `glyph=post_race_stats`, `zone=default` [D data]. The
  front-end renderer's setup 0x4E2750 registers the trigger names with 0x4F41D0: `cameraspring`
  0x4DCC20, `noisedampen`, `material` 0x4DCCE0, `camera_shake` 0x4D3A70 [D]. The `material`
  handler 0x4DCCE0 takes the glyph's material library (0x4C9C70 by the glyph's library index),
  reads `lerpdelay`, `lerpduration` and `zone`, and with a zone calls 0x4D73B0; with `glyph` it
  finds that node (0x480800, a dotted path) and links it under the library (0x480BD0) [D]. 0x4D73B0
  finds the zone (0x4D0930), sets the delay (+0x14C, default 0.25 s) and duration (+0x150, default
  0.5 s), takes the zone it was entering (+0x144) as the one it leaves (+0x140; none when the
  duration is 0 or the renderer's instant flags +0x6E/+0x70 are set), the new zone as +0x144 and the
  elapsed time +0x148 = 0; without a zone to leave it copies the new values at once. Each frame
  0x4DFC00 adds the frame time; until the delay the weight is 0, then `2u² − u³` of
  `u = (elapsed − delay) / duration`, and past the end the old zone is dropped; 0x4D0100 blends
  every light, reflection and glow value linearly (colours through 0x4F21E0, the locked flags
  switch at weight 0.5) [D]. So the stats screen's entry eases the `ingame` library from
  `leaderboards` to `default` over 0.25 + 0.5 s. Port: `fe3d::ZoneCue` (the handler),
  `fe3d::ZoneBlend` (0x4D73B0 and the 0x4DFC00 timer), `fe3d::Lights::lerp` (0x4D0100); the results
  art (`results_art::Lighting`) gives each screen its cue: the stats screen the event its enter
  sends, the results list and the drift board the `enter` cues naming their `titles` and `title_01`
  glyphs (zone `leaderboards`; [I] that those glyphs' `enter` plays when the screen enters). The
  first zone is set at once [I]. [I] The port blends the ambient colour too, which 0x4D0100 leaves;
  no `ingame` zone sets it. Tests: `material_cue_reads_zone_and_timing`,
  `zone_blend_waits_eases_and_lands`, game data `screens_enter_their_lighting_zones`.
- The locked lights turn with the glyph a cue names, not with the camera (FRONT_END_FLOW.md section 2).
  On these screens that is the same [V fePersistentDatabase.pssg]: `post_race_stats`, `titles`,
  `title_01` and `terminal_damage` stand unturned in the pause world (`title_01` is turned by 90° inside
  its `titles`, which is turned back by 90°), every rotation track of `Anim!96` on the screens is zero, and
  the camera at the frames used (0 s, 1.333 s, 6.333 s) stands at (0, 0 or -0.296, 0) and looks at
  (0, 0, -64.0 or -48.8): 0.35° at most. The port may therefore give them the camera's matrix.
- Not ported: +0x1A4 = 30.0 set by the enter (meaning not traced); the ghost-car details and the
  pages of the other stat ids.

#### Wreck screen

`ScreenTerminalDamage`, glyph `screen/terminal_damage` of `fePersistentDatabase.pssg` (root
`terminal_damage_root`: `title`, `header`, `subheader`, three `terminal_damage_row`, one pill row).
`results_art.rs` draws it as `Screen::Wreck`.

- Order [D: flow.bin]: flash, fade, delay, the silent crash replay, then `pause_increase_blur` (0.3 s;
  `PostRace::wreck_effect`) and the page. Instant Replay takes the effect back, and the page enters
  again afterwards.
- The enter function 0x532080 [D] sends `update_lighting_pause`, or `update_lighting_pause_dark` for
  a track with `use_track_tone_map`, and fills the rows:

  | row | label | value | source |
  | --- | --- | --- | --- |
  | `row_1` 0x524270 | `terminal_damage_stats_crash_speed` | whole mph or km/h | 0.95 × the greatest of the car's last ten speeds (0x9B8680) |
  | `row_2` 0x524330 | `terminal_damage_stats_crash_force` | `%.2fG` | v² × 0.050968397, with v = the impact's strength × +0xD16C × 0.44803 × +0xD22C, held between 0.77 and 1 of that speed |
  | `row_3` 0x5243D0 | `terminal_damage_stats_damage_percentage` | whole per cent | 0x9C5AA0: the greatest of the six component levels, raised to at least 0.8 for a wrecked car |

  0x5A0000 stores speed and force when the car is wrecked; the port reads both in the first frame of
  the terminal damage (`Crash::read`).
- [M] At 2560x1440 the board stands 4 x 52.276 units away (keys 0 and 1.333 s of `Anim!96`) under
  the race's 52 degrees, uncut (52.1 measured). While a question is open the pills stay, all dark.
- [I] The port uses the light of zone `default` for every track.
- AUTHORED: a mouse or a finger selects a pill directly, on this page and on the boards
  (`results_art::point_pills`).

#### Finish replay and Results

F1067. The installed `system/flow.bin` directs both `c_post`
(Career) and `f_post` (Race Day) from regular Stats `continue` to `stats_flow_looper`, then
`replay_enabled_check`. The looper's transition handler (0x507EA0) can return `loop` instead of
the base link. The enabled branch stops the current replay, starts playback (`StateReplayBegin`
enter 0x59AED0), fades in, and holds in `StateReplay` until exit or loop (0x57E260).
`StateReplayEnabledCheck` selects `enabled` only when both the race-world byte at +0x2244
and its controller's byte at +0x14C are nonzero (0x57D7E0); the meaning of the two flags
is open. The playback node runs under `c_post_replay_interface` in Career. The disabled
branch goes to the results chain. The Stats `no_replay` link has its own quick darken/reveal
and jumps to the results discipline selector.

The desktop regular grid race now uses a non-menu `FinishReplay` stage on leaving Stats
when there is a readable recording. The same full replay player is used as for View
Replay; Results is shown and the field classified after the replay exits. The replay
exit frame does not also go to the post-race menu.

The Career and Race Day flow both use `overlay_fade_off` before replay play, `overlay_fade_on`
on the replay's `NEXT` and `loop` links, and `overlay_fade_off_no_wait` around generic Results
(F1068). These are the normal 1 s overlay events. The port
starts covered, prepares the first replay sample, and reveals it before advancing replay time.
On loop or exit it holds the replay shot until the overlay is black; it then rewinds or returns
to Results, respectively. One Replay Exit press is enough during either
transition. During reveal it fades back from the current opacity. During
loop it keeps the running fade and goes to the board instead of rewinding.
Before the first shot it can return immediately under the existing cover.
Regular finishes without a recording use the shipped `no_replay`
overlay pair (`quickest`, 0.5 s each), with the Results menu becoming active as reveal starts.
Unattended results checks and builds without the overlay retain the direct handoff.
Results' separate View Replay pill, the native Stats loop condition, special-event branches and
the camera handoff are still open for this presentation.

#### The native Results camera anchor

F1072. The world anchor and the PSSG art framing are separate.
`StatePostRaceMoveCamera` reads `post_race_stats_cam`, `switch_to_pause_cam`, `state_delay`,
`upwards_offset`, `sideways_offset` and `backwards_offset` at 0x58B380. Its enter method
0x583E10 reads entries 0 and 1 of the race manager's selected group at `+0x23C` (0x911840),
reuses the first if the second is absent, and builds the base position and direction
from their vectors. With no valid entry it sends an identity matrix. The race placement
path sets the group at 0x633482; `0x914560` falls back to type 1 with any subroute when its
requested group is missing. `use_drift_slots` requests type 5 and subroute 0 before the
camera lookup and restores type 1 on exit. An ordinary Results state leaves the
already selected grid group alone.

The offset branch looks up `post_race_cam_offset` by the active `track_model.file_string`
and `route_string` (0x4E0D80, 0x4E0EB0), applies it to the target y component in the
centimetre-space calculation, and uses zero if the XML value is absent. The installed
`frontend/persistentdatacommon.xml` specifies it on 32 routes (e.g. Donington 0: 8.0,
Washington 0: −4.0, Spa 0: −5.0, Spa 1: 12.0). The enter method offsets sideways/backwards
in the constructed frame, casts from y = −10,000 to +10,000 m at the resulting x/z
(0x96B7F0), applies `upwards_offset * up.y` above the hit, and sends the matrix, style
and switch flag through `MovePauseWorldToCamera`. The generic Results state in `states.bin` requests `instant`,
1000 back, 0 sideways, and 215 up. This is a fixed authored world placement; the
car-mounted `replay_roof1/2` shots belong to Stats.

**Hosted PC comparison** (F1075). In the
1280×1024 Donington GP / Pro Tuned / Supra Race Day retirement, DRIG uses the
expected eye `[-189.3445, -10.246249, 14.599898]` m; it faces down the same
straight with the grandstand left and the pits right. The original shows one title,
a framed 12-row Positions table with margins, driver/team/flag data and three
pills (Continue, View Replay and Restart Race). The port shows two title meshes,
clips the artwork horizontally, shows generic driver names and no team or flags,
and still draws Exit and the driving help. The reference also has letterboxing
and a Continue hint under the pills. This verifies the hosted Results transition
and world anchor, with the original screen layout and lens still open.
The installed `ScreenPostRaceResultsGenericRace` binds `title_1` and
`table_title` only. It declares four available pill slots; the three visible
on the original retirement frame are therefore a runtime choice.

The shared board binds only `title_1` and composites the Results art at
its fitted 16:9 size, with black in the unused margins. The sizing keeps
the camera's art projection within narrow windows; Stats and the separate
drift scoreboard use their own framing. The driving diagnostic help is
hidden while Results is shown. See F1077.

**Generic Results controls.** Native enter `0x550E00` calls `0x54DD70`
to select from four possible slots. In ordinary Race Day, Continue
and Restart Race surround View Replay when playback is available. In
ordinary Career, Continue and optional View Replay are followed by Exit
only when another round remains and Pro Mode is off. Both retirement and
finish use the same itemflow. The port uses its actual readable replay
window; the original tests replay enable flags. The Le Mans, derby, drift
and touge results enter through the same routine, so every career race
follows this rule (`ResultsMode::CareerField`, `CareerDrift`; a career
race never offers Restart). The drift scoreboard before the results has
Continue and View Replay only.

Career Continue accepts the result and reaches the event-round increment
at `0x826BE7`. Confirmed Exit takes `StatePostRaceExit`'s `user_exit`
branch (`0x584AF0`) and clears only this round's result through `0x655330`.
Earlier rounds remain, and the next visit to GRID World can resume the
same round. DRIG similarly returns with the unfinished event untouched.
Its existing event page handles resumption; the original's separate
Unfinished Event prompt and direct next-round loading on Continue are
still open.

**Retire Race handoff.** The ordinary Career and Race Day Pause graphs
hold the race through a normal one-second darken, finalise classification
at `0x585E00`, then begin the normal one-second Results reveal. The native
replay-enabled path can initialise its controller while black; neither
branch starts interactive replay or displays Stats. DRIG makes the same
visible handoff with the shared fade and existing classification writer.
This keeps the pause tick fixed and does not change the recorded stream.
The installed ordinary Pause path opens after Go; the port still accepts
its existing earlier Pause input.

**Board frame.** Generic enter `0x550E00` → `0x54E010` → `0x51D2F0`
selects `noscroll` at or below visible capacity, `scroll` above it, then
sends the visible row count. The shipped `Anim!7` moves the base and
scales the middle and face; at 12 rows the base is at local Y
−28.461454. The port selects and sizes this artwork independently of the
title, standings cells, outer overlay, and world camera.

**Overlay and camera split** (F1081).
In the matched 1280×1024 reference, the black bands are the authored
orthographic overlay. The `Anim!160` quads project to opaque inner edges
at y=141.75 and 871.30, and the 85%-black `player_bg`/`scroller_bg` strips
extend inward to y=174.92 and 838.21. The reference pixels agree at both
horizontal margins, and the world is visible through the inner strips.
That is independent of the port's fitted Results art canvas. The authored
art lens is 42.653858° in all fourteen `Anim!96` FOV keys; the exact
Results hold is still open. Native Pause (`0x597430`) and Stats
(`0x537170`) choose `_43` back clips below 14:9. The 5:4 still does not
establish which clip was held when Results became visible.

The world-anchor message carries a matrix, style and switch flag. In the
standard Results branch the switch flag is false: the `0x4EDA90` frame
update produces the world-camera output from the carried race FOV unless
an FE-node or explicit FOV override is active. The art camera's FOV does
not identify that lens. Both standard Career and Race Day also copy race
postprocess groups and request `post_race_blur_instant` (`fepause_final`,
zero duration). Compare
static background landmarks before changing the world lens, and validate
the overlay, art and postprocess changes separately.

**Lens and sway of the scene behind the results** (30 December 2026). Our pages on five routes
(Nurburgring 1 and 2, Milan 0, San Francisco 0 and 4) were laid over 13 recorded pages of the
original at 1280x720, by the edges outside the board.

- [M] The place is the original's on every route: F1072's anchor holds.
- [M] The original shows less: the match is best at a scale of 1.12 to 1.143 and falls off at 1.165.
  So the scene has the lens of the boards, the race's 52 degrees cut beyond 14:9 (8/7 at 16:9), and
  not the 0.954 of the intros and staged results (1.198). Port: `camera::after_race_fov`.
- The view sways. [M] Between two recordings of one place the scene is shifted by up to 60 of 1280
  pixels sideways and 70 up and down, the board by at most a fifth of that and not up or down. So the
  camera goes round a point near the board, the front end's noise in its usual form
  (`camera_noise::orbit`). The art confirms it: the target of `camera1` lies 195.4 units ahead and the
  results 246.8, so the board should move by 0.21 of the scene's shift; 0.2 was measured. [D] 0x4CD3B0 (message 0xDAAD94) reads the noise and spring values from the
  block `pause` if the message's byte +0x10 is set, else from `in_game_cameras`; the race intros
  (0x59DC9E, 0x5A203F) clear it, 0x503932 and 0x59762A set it. [I] The pages after a race use `pause`
  (0.05 rad, rate 0.15): which of the senders runs before them was not traced.
  Port: `post_race/results_camera.rs` turns the scene and the board's camera together.

**The board's size** (26 December 2026). Three things place the results and the drift scoreboard:

- The key. After a race the camera state 0x537170 plays `chase_close_back` (from 14:9) or
  `chase_close_back_43` in `Anim!96` [D]. [M] In the original's pictures both boards stand at the end
  of the `_43` clip, 6.333 s, at 1280x1024 and also at 2560x1440: the results at x -30, y 13.375,
  z -61.695, the scoreboard at x -29.48, y 13.375, z -62.695. At 2560x1440 this gives the results' step
  to the left (0.0099 window heights measured, 0.0099 computed), the scoreboard's step up (0.0024 and
  0.0023) and the ratio of the two sizes (0.983 and 0.984). Why the wide window takes the `_43` clip
  was not traced.
- The lens. 0x4EDA90 keeps the race camera's lens [D], 52 degrees for the chase view, not the art's
  42.65. [M] 1.026 window heights at 1280x1024 and 1.178 at 2560x1440 (1.025 and 1.172 computed): a
  window wider than 14:9 cuts the picture's top and bottom as it cuts the bars
  (`transition::bar_fit`, `results_art::after_race_focal`).
- The pile. Title, table and pills are one `stacker_top=button_stack` in `anchor_y=anchor`.
  GlyphAnchorY (factory 0x4C1460, vtable 0xCBD148, factor (0, -0.5, 0); load 0x4A6ED0, update 0x480C00)
  keeps the pile's middle where the file has it, and the stacker (0x498DF0) closes the place of the
  hidden `text=title_0` [D]. So the pile stands 1.2 units higher than authored, and each row under
  twelve lowers title and table by half a row and lifts the pills by half a row
  (`results_art::pile_lift`). [M] -1.06 and 2.74 units for 12 and 8 rows, -1.2 and 2.8 computed.
- The statistics keep their own key, 1.333 s, and take the race's lens too: with the key 6.333 s their
  text was a fifth smaller than the original's [M].

**The boards' surface** (30 December 2026). A board, its frame and its buttons mirror the track around the
car (`car_reflections::SceneryEnvironment`) and take the race's colour balance, as the original draws
its effect over them (`results_art::in_the_race`) [M: pictures of the same track]. The original's
scratch map must not cover the board: in San Francisco, Washington's streets, Detroit and Okutama
every piece is clean, so the port reads the map at one point only, as the pause menu does.

The statistics keep their old key and lens until they are compared with a picture of the original.
The race behind the boards is not dimmed; it has the pause effect (`PostRace::board_effect`). The
bars, strips and the Continue hint around the board are the shared panel's, as on every other page
(`post_race::present_page`).

**Driver labels and flags** (F1080).
The native row fill `0x54D270` gets the driver label via `0x4DF740`, which
localizes `first_name_string_id` and `surname_string_id`. `0x4D5730` resolves
the driver's `nationality.file_string`; `0x51BBB0` selects it on
`list.%d.anim.content.flag`. Message `0xDAAD34` reaches `0x4A7AA0`, then
`0x48B870` forms `<glyph>_<selection>` and replaces `TDiffuseMap`. The
shipped FE flag glyph uses a full-image quad with the placeholder
`basic_image.tga`. `frontend/b_persistent.pssg` provides the real textures
by `image_flag_<file_string>`; 60 nationality strings resolve, covering
all 703 installed driver rows. This is separate from the driving name-tag
atlas index.
The installed Race Day driver pool resolves a localized name, team and
bundled flag for all 16 candidates, including the first row in the
Donington reference. This data is not yet attached to the port's Results rows.

**Results rows per screen and the player row** (F1442, rows 223, 383) [D static].
- `ScreenPostRaceResults` subclasses share the enter method `0x550E00` and the
  slot-33 method `0x54E430`; slot 31 sets the column titles and slot 32 fills one row:

  | screen | vtable | titles | row fill | cells written |
  |---|---|---|---|---|
  | base | `0xCCF1C8` | `0x5A42B0` | `0x840DD0` | – |
  | generic race | `0xCD1598` | `0x52E2C0` | `0x53FE10` | via `0x54D270`: position, driver, car, flag, time; plus difference, points, car and class |
  | demolition derby | `0xCD1630` | `0x51C930` | `0x5406A0` (`figure8_standings`) | – |
  | Le Mans | `0xCD16C8` | `0x51CA40` | `0x5409F0` (`le_mans_leaderboard`) | – |
  | drift | `0xCD1760` | `0x51CBB0` | `0x540E50` | position, driver, flag, team, car, score, points |
  | touge | `0xCD17F8` | `0x51CE80` | `0x541990` | position, driver, flag, team, time, difference |

- The shared row writer `0x51BBB0` sets `list.%d.anim.content` to `drift_results`
  for competition formats 3, 0xB, 0xD and 0x10 offline (else `online_leaderboard`),
  then `.arrow`, `.driver`, `.car`, `.position` (row + 1 + base) and `.flag`.
  Points are written only for those four formats. The row state is `player` for
  the local player, `friends` for a friend, else `deactivate`.
- [D] No writer on the generic path (`0x54D270`, `0x51BBB0`, `0x53FE10`) sets a
  `.team` cell was found, although the generic titles at 0x52E4F0 include Team and
  the drift and touge fills write it. [O] The generic rows do show it: 26 of 26
  recorded pages (career races, driver offers, own events, derbies, test drives and
  the Le Mans class table, 27 December 2026) name every driver's team, as in F1075.
  The static search missed the writer. The port fills the column from the driver's
  team; a race from a settings file with drivers called "AI n" has none.
- The car cell (`0x4D6860`) starts as "NOT INITIALISED!", looks up the car's
  `vehicle_livery` row by `vehicle_id` and joins two localized names with a
  space (`0x6014A0`: the strings at +0x1C/+0x44 then +0x14/+0x3C). [I] The
  livery or team name followed by the car name.
- **Player row.** `0x4DF740` takes the profile path when the row's driver id is 0
  and its flag at +8 is set: `0x5E8790` reads `Player_FirstName` and
  `Player_LastName` from the profile key table (`0x8807E0`) and prints
  "first last", or whichever one is set. Other rows use the localized
  `first_name`/`surname`; an optional length limit truncates through
  `0x4D63A0`. [D] The original therefore shows the profile name, not "You".
  `0x4D5730` returns an empty flag name for driver id 0, and `0x48B870` hides the
  flag image (visibility bits 4 and 5 at +0x24) when the selection is empty, so
  the player row has no flag. The car cell is filled as for every other row.
  [O, port] The port shows `[game] player_name` (row 383), or "You" without one,
  on the results, the race HUD, the drift panels and the career standings. It
  hides the flag and fills the team with `results_team`.

**Grid record binding and position check** (F1076).
The constructor 0x90AB50 writes the same A, B and C corners as
`grid_formats::grid::Marker::corners` at `+0x20`, `+0x30`, `+0x40` respectively. The
anchor starts halfway between `B0` and `A1`; its direction is made from the target
halfway between `(B0 − A0 + C0)` and `C1`, after applying the route's signed Y offset
to that target. The two records are positions in the group vector: 0x916BF0 appends
each recognized child as it walks the native sibling links. The grid type table
at 0xD0E3E0 names 1 `start_standing` and 2 `start_rolling`, among other types.
The loader uses a name token, so names such as `grid_start_standing00` are valid.

The local CPU probe found the parent group of the spawn marker in `grids.pssg`, took
its first two slot children in file order, and read them with the shared marker reader.
It then cast an upward ray through the shared `track.jpk` collision reader.
All six reconstructed positions hit ground. Clearance after projecting the authored
2.15-m lift onto world Y was 2.146–2.150 m. Using slot numbers `00` and `01`
instead moved the reconstructed eye horizontally by 5.655–144.005 m.

| Route | First two file-order slot IDs | Target Y correction | Pitch change from zero offset |
|---|---|---:|---:|
| Donington 0 | 12 / 13 | +8 cm | +2.291° |
| Spa 0 | 19 / 18 | −5 cm | −1.432° |
| Spa 1 | 19 / 18 | +12 cm | +3.434° |
| Washington 0 | 02 / 00 | −4 cm | −0.711° |
| Istanbul Park 0 | 12 / 19 | absent | 0.000° |
| Shibuya 0 | 11 / 10 | absent | 0.000° |

**Native load order and DRIG presentation** (F1059).
The table above is a file-order control. `PNode::load` (0xBA0FF0) reads children through
its input cursor and calls 0xBA1480 on each node. The latter copies the old
`parent+0x30` head to the new child's `+0x34` sibling and sets the parent head to the
new child. `0x916BF0` then walks that list from the head and appends the grid records.
Consequently the native pair comes from **reverse file order** within the selected group.
This moved the reconstructed frame by 20.406–144.005 m compared with the file-order control.

| Route | Slot records after native insertion | DRIG eye (m) |
|---|---|---|
| Donington 0 | 00 / 01 | −189.344, −10.246, 14.600 |
| Spa 0 | 01 / 00 | −288.779, −7.537, −283.791 |
| Spa 1 | 01 / 00 | −203.122, −14.557, −458.008 |
| Washington 0 | 03 / 04 | 6.367, 26.726, −493.862 |
| Istanbul Park 0 | 00 / 01 | −132.877, 4.663, 433.851 |
| Shibuya 0 | 00 / 01 | 147.184, 33.852, 68.540 |

`grid_formats::grid::start_records` finds the group via the race's spawn slot and reads
its first two native-order records using the same marker decoder as the driving spawn.
The desktop regular grid race uses the anchor when generic Results or its confirmation
is visible. The world view uses the car's exterior lens, the presentation retains its
own PSSG art camera, and the saved driving view is unchanged. The exact native lens and
the world/art composition still need a matched window comparison. Unavailable anchors
retain the driving camera; other disciplines keep their existing presentation.

**Live reference** (F1057): the Donington GP
Race Day/Pro Tuned retirement result was captured at 1280×1024 with a Toyota Supra.
The view faces back along the starting straight, with the grandstand left and the
pit buildings right. The board shows 12 rows, country flags, a DNF for the player, and
Continue, View Replay and Restart Race. This is the retirement branch; it does not
establish which buttons ship for a completed Career result. The matched DRIG window
frame is still pending.

Row state colour [I]. The text materials carry DiffuseColour 0.1 (`fe_shadersetup.xml` gives the
front-end instances a DiffuseColour/Alpha and a GlowAmount stream), which reads dark on the grey
panel. Every animation of `text_pill_optiontitles#DiffuseColour` and
`text_pill_subtitles#DiffuseColour` in the three packages has the same keys, with no time ranges:
0.10 at 0 s, 0.83 from 0.33 to 0.67 s, 0.10 from 1.00 to 1.33 s, 0.83 at 1.67 s. The authored 0.1 is
the first key. 0x54D270 sends each row (`list.%d` and `list.%d.cursor`) the state `player` (when
FUN_004d99b0 holds), `friends` (FUN_004d9a00) or `deactivate`; FUN_00475f70 builds the state
message, and `persistentdatacommon.xml` gives `activate`, `reactivate` and `deactivate` 0.21 s each.
The cursor pill (`pill_glow_txtrd_3`, in the same 1.67 s animations, beside `text_pill_titles`) is
0.10 at 0.67 s, orange (1.0, 0.79, 0) at 1.00 s and 0.60 at 1.33 s. So each animation has two held
windows on its DiffuseColour curves, ending at 0.67 s and 1.33 s. The port reads the first as
`deactivate` (light text on the grey panel) and the second as `player` (dark text on the lit pill).
Each animated material gets one instance per state, sampled at the window end
(`results_art::hold_ends`, `animation_states`, `state_colours`). The player's row uses the
`player` instances; the other rows and the fixed items use `deactivate`. Each material takes its states from
the shortest animation that gives both: the 8.63 s animation of fePersistentDatabase keys dozens
of components at once, and its merged windows end elsewhere (the pill would read 0.2 in both). This
works for any material whose DiffuseColour an animation keys. The first window shot (F810), with the authored
0.15 pill, showed the player's row dark on dark. Which key range each state plays was not traced. The pause post-process of
`persistentdatarender.xml` (`fepause_final`: ToneMapFast with lumMin 0.2, lumMax 0.6, adaptMax 0.5,
bloomAmount 0.4) also
brightens the screen in the original; the port draws without a tone map (`Tonemapping::None`).

### 6.8 Text and shaders of the race HUD (row 597)

Text nodes (`rd4text` in `Osd/sceneconfig.xml`, class vtable 0xD0AA98) [D]:

- **Box.** The node mesh's bounds. A width or height below 0.1 counts as 1 (0x8D4F40).
- **Size.** em = 1.2 × box height (0x8D4410, constant 0xE4E9E4). The port used to fit the font's
  ascender to descender into the box, which made all text about 1.4 times too small.
- **Alignment.** (x0 + x1) / width below −0.2 is right, above 0.2 left, else centre (0x8D0380). The
  same ratio in y gives top, bottom or centre (0x8D0300).
- **Baseline.** 1 unit above the node's origin for a bottom box, lower by half the ascender for a
  centred one and by the whole ascender for a top one (0xB0B430).
- **Too wide.** A line wider than its box is scaled in x to the box width, its height unchanged
  (0x8D4310). While box / width is below 0.7, a text of more than 3 characters first loses
  characters at its end, and three dots replace them when 2 or more went (0x8D33F0).
- **Chains.** A text under another text keeps the gap between the two saved boxes and moves whenever
  a width changes (bind 0x8D2F40, update 0x8D3240). So "LAP", "1", "/" and "6" stay close together,
  and the position counts back from its right-aligned total. The port moves the child node
  (`osd_scene::Link`, through the offset that also carries authored moves).

Pixel programs, read from the shaderpack's compiled code (`osd3d_*`, `osd2d_font`) [D]. All of them
compute on the stored (sRGB) values, without decoding:

| Effect | Colour | Alpha |
|---|---|---|
| `flat_colour`, `flat_colour_text` | colour | `AlphaScaler` |
| `flat_image`, `osd2d_font` | texture × colour | texture × `alphaScaler` |
| `special_image` | (texture + glow map × `glowScaler`) × colour | the same sum, clamped, × `alphaScaler` |
| `maskramp` | colour | red × `AlphaScaler` × smoothstep(1 − `Ramp` ∓ `Feather`, green) |
| `needleblur` | texture × colour | (texture − (1 − blur)) / blur × `alphaScaler` |
| `reflect_colour_text`, `_flat` | colour × (`LightScaler` × LightMap(n) + `ReflectionScaler` × Emap(r)) | `AlphaScaler` |
| `reflect_colour` | colour × (`LightScaler` × LightMap(n) + `ReflectionScaler` × environment(r)) | `AlphaScaler` |
| `reflect_image` | texture × the same | texture × (`LightScaler` + `ReflectionScaler`), clamped, × `AlphaScaler` |

- **Dial scale and red zone** (0x8EE2B0, 0x8EFEF0). The face is the range (8000, 10000 or 12000)
  nearest to the rev limit + 2000. `redzone` is sought to 2 (1 − limit / range) + 0.1; its `Ramp`
  runs linearly from 0 to 1 and `dial_redzone`'s green over 135 degrees from 12 o'clock, so the red
  starts at the car's rev limit. The ranges `12`, `10` and `8` of `outer_face` each end at their own
  face (scrollY 0, 1/3 and 2/3) [V], and the original plays the range to its end; the port held the
  start and so showed the next larger face until 25 December 2026. The port used to pick the smallest range above the limit and to
  mark its last 2000 rpm.
- **Shift and gear lights** (0x8F06F5, 0x8F0745). `light_gear` and `light_revs` are sought to the end
  when on and to the start when off. The port used to play their `off` range, which runs from the
  dark key to the lit one, so both lights stayed lit.
- The light cube is read along the normal n, the environment along r = model × (n − 2 (n·e) e), e
  towards the eye; both directions are used with x and z negated.
- environment = the race's live environment cube `_TEnvironmentMap`, turned by the game camera
  (`_GameCamMatrix`), with contrast, brightness and desaturation (the dial's centre: 3, −1 and
  0.85; reflection 0.5, light 1, alpha 0.45). The port reads the car reflections' live cube, turned
  by the race camera; without one (reflections off) the scene's own soft cube (AUTHORED).
- **Blending** [D]. The programs' results are blended on the stored values too. The port's OSD image
  therefore holds display values (`Rgba8Unorm`), so its layers blend among themselves as in the
  original, and `osd_display.wgsl` puts it over the picture with `display_blend`. Until 27 December
  2026 both steps blended linear values: the half-transparent dark disc and the damage icons came
  out too light, without the dark centre (row 728). The front end's 3D texts, which use the same
  shaders, keep their linear composition (`OsdDisplay::new`).
- **Edges.** Texture coordinates are interpolated at the covered part of a pixel (centroid). At the
  dial's top and bottom the multisampled edge otherwise read the neighbouring face of the atlas as
  thin yellow lines.
- Before, the port read both cubes along the usual reflection and multiplied linear values, so the
  leader's pill was orange instead of yellow and the dark pills were nearly black.

### 6.9 Size and margins (AUTHORED)

`[osd] hud_scale` (50 to 150 %, steps of 5), `hud_margin_x` and `hud_margin_y` (`original` or 0 to
20 % of the screen, steps of 1) are the port's own options (`hud_layout.rs`). At their defaults,
100 % and `original`, nothing is moved: every vertex keeps its place.

- The HUD falls into six groups: lap and times (with the drift points and the message box),
  position and names, minimap, dial, the top middle (drift combo, penalties, wrong way, hints) and
  the bottom middle (drift angle). The first four grow and shrink about their visible corner, the
  last two about the middle of their visible upper or lower edge. The name tags over cars belong to
  no group and stay as they are.
- A margin is the distance of the visible edges from the edge of the screen: the letters, the dial
  with the gear number, the frame of the minimap, the list of names. With a number all groups at one
  edge line up there, `hud_margin_x` in percent of the width and `hud_margin_y` in percent of the
  height; 0 touches the edge at every size. `original` leaves every group its own distance from the
  original's layout data, at every size. Measured in a 1920x1080 picture of the port: 147 pixels
  (7.7 %) at the sides, 155 for the minimap; 98 pixels (9.1 %) at the top, 88 under the dial's
  rev lights and 86 under the minimap. Pictures of the original at 2560x1440 show the same edges
  within 2 pixels [O]. The meshes reach further out than what is seen of them. The minimap's flag
  stands 5 pixels outside its frame, so the frame keeps 0.3 % at 0. The row in PC Settings shows
  "Original (8%)" between 7 and 8 % and "Original (9%)" between 8 and 9 %.
  There it has no slider, for the words need its room.
- Scale and shift are applied to the vertices after the projection (`osd.wgsl`, `place`). The layout
  changes, not a rendered picture, so texts are drawn at full resolution at every size, and the reflections and the
  drawing order, which depend on the scene, stay as they were.
- No value may push a group off the screen or onto another. The margins hold; the size grows over
  100 % as far as there is room between them. A margin that does not fit at the size up to 100 % is
  held at the largest that does. With the original's margins an ordinary race takes the whole 150 %
  at 16:9 and wider and 107 % at 5:4, where the original's groups already fill most of the width.
  A touge (the penalties) takes 145 % at 16:9 and 101 % at 5:4, a drift event (the combo and
  the hint) 134 % and 100 %. At 0 % there is more room: a race takes 140 % at 5:4.
- `[osd] heat_display = on` shows the temperature of the four tyres and brakes by colour
  (`heat_hud.rs`; off by default; only with one of the heat extras on, [HEAT_MODEL.md](HEAT_MODEL.md)).
  Blue is cold, light is right, yellow and red are too hot. It takes the free place nearest to the dial's
  lower left corner at the dial's size (`Taken::near_dial`), keeps the middle of the screen free, and
  shrinks where touch buttons leave less room.
- `[osd] drift_meter = all` (F2013, owner's wish) shows the drift meter in every view; the default,
  `original`, keeps the original's two. From the bumper and the bonnet it stands where the original has
  it. That place, the bottom middle, is the steering wheel in the cockpit and the car in the chase
  views, so there it stands right of the minimap, on its lower edge and at its scale
  (`meter_aside`). Where buttons, other groups or a narrow screen take that place, it takes the
  nearest free one left of the middle, smaller if need be. The other groups do not move or change
  their size when the view changes.
- With touch buttons on the screen the drift meter stands between two of them, in the middle of the lower
  edge, in every view that shows it (section 6.10).
- With touch controls the HUD has a standard arrangement (section 6.10). Where the player moved buttons, so that
  it does not fit or belongs to an older layout, the HUD gives way to the buttons as they are drawn
  (`Mobile::buttons`), as follows. The upper groups shrink until no button lies on them. The minimap stands
  under the lap times and the dial under the names, both above the highest button under them, and the
  drift angle above the buttons in the middle. Where the space between is too low, they shrink, and
  the upper groups grow over 100 % only as long as that costs the lower ones nothing. The countdown's
  box and the list of damaged parts stand right of the minimap. If there is no room for all, first
  the margins give way, then the size.
- Without touch controls the list of damaged parts stands between the dial and the edge of the
  screen, as before, or left of the dial where that strip is too narrow (`damage_hud.rs`).
- The app does not know a phone's camera cutout. Android up to 14 keeps the window beside it;
  from Android 15 on a small side margin can put a group under it (row 647).

**The size at 16:9 [D].** The ranges of the scene's own layout animation (`osd_layout`: `1.2`, `1.3`,
`1.6`, `1.7`) hold only a sideways translation of the left and the right groups (160, 135, 53 and 0
units). None holds a scale, and the camera's vertical field of view is fixed. So the original's HUD
takes the same share of the screen height at 16:9 as at 5:4, where the port was compared with
recordings of the original. Pictures of the original in a 1280x720 window confirm it [O, 2026-12-24]: the
rims of the dial and the minimap, the names and the lap block stand within 3 pixels of the places
the layout data gives.

Tests: `hud_layout.rs` runs every allowed combination in every kind of event at 5:4, 4:3, 16:10, 16:9,
20:9 and 21:9 for the screen edges and for overlaps. `no_touch_button_and_no_group_lies_on_another` does
the same with the touch buttons of every way to steer, for both hands and both gearboxes, at 4:3, 16:9,
19.5:9 and 20:9.

### 6.10 The phone's race screen on one grid (AUTHORED, [F2048](../log/F2048.md))

With touch buttons the race HUD and the buttons stand on one grid (`touch_grid.rs`, `hud_layout.rs`
`Screen::on_grid`). Lengths are half screen heights.

| Line | Where |
|---|---|
| Margin | 0.12 from every edge to pedals, map, dial and texts |
| Pedal columns | a pedal is 0.46 x 0.82; two round buttons (0.36) with their gap (0.10) are as high as a pedal |
| Lower row | camera, drift meter, look back, the handbrake and the lowest gear button share one middle line |
| Small buttons | camera and look back 0.40 left and right of the middle; tilt centring and pause above them on the same two axes |
| Rings | the rings of map and dial are as wide as a pedal and stand on the axes of the outer pedal columns, in the upper corners |
| Texts | lap, times and points right of the map, place and names left of the dial, on the same upper margin |

- **One place.** Nothing moves with the view, the kind of event, the gearbox or the way to steer: camera, look
  back, pause, gas, map, dial, texts and meter have the same place for tilt, drag, buttons and stick. Hidden gear
  buttons keep their room. A left-handed layout swaps the two sides of pedals and steering; the small buttons, map and dial
  stay.
- **The drift meter** stands between camera and look back, also from the views in which the original
  has none (`drift_meter = all`). In the chase views it covers a part of the car there, in the
  cockpit a part of the steering wheel; the owner chose that place.
- **The tilt steering's bar** lies under the lower row and is as wide as the row.
- **Narrow screens.** Up to 20:9 everything has its full size. Below, the gaps between the columns shrink first, then the
  columns, so that three of them and the small buttons fit side by side; the same for every way to steer. The size of the
  columns is 0.82 at 16:9 and 0.53 at 4:3, where a tablet makes up for it. The rings follow the pedals, the texts their room.
- **Size and margins.** `hud_scale` over 100 % makes map, dial and texts larger as far as the row has room: 102 %
  at 20:9, 111 % at 21:9. The drift meter takes up to 145 %, the messages at the top as much as leaves the buttons
  free. A margin in percent moves map, dial and texts; one that would cost them more than a fifth of their size gives way.
- **Cutout and corners.** The columns move in from the side of a camera hole as before (`safe_area.rs`); map, dial and texts
  keep at least the hole's distance.
- **Layouts moved by hand.** A saved change is a way from the button's standard place, so a way to steer that was changed
  before the grid keeps the places of that time for all its buttons (`layout_before`), and the HUD gives way
  to them as in section 6.9. Reset in **Edit touch layout** goes to the grid. What is changed from then on is saved with the
  mark `stick.grid` and counts from there.

Tests: `everything_stands_on_the_grid_and_nothing_on_anything_else` runs every way to steer, both hands, all events,
seven shapes from 4:3 to 21:9, five camera holes, three sizes and six margins, and compares the places between the ways
to steer; `touch_grid.rs` checks the lines above and the saved layouts; `the_fps_counter_stands_on_nothing` runs on the grid too.

### 6.11 Corner speed light (AUTHORED, row 843)

The game's texts name a HUD switch that no page shows, `osd_options_corner_light_toggle_title` (Corner Speed Light). The files
hold no picture and no rule for it. The port's own one is in `corner_light.rs` and `corner_light.wgsl`; its row stands on Screen
Setup and in PC Settings > System, with the game's name.

- **Values:** Original (default), Three colours and Off, `[osd] corner_light`. Original is the original's red light of
  section 6.4, unchanged; the port then draws nothing of its own.
- **The light in three colours** stands in the place of the original's excessive-speed light (section 6.4) and replaces it while it
  is on. It reads the same severity: green at 0, yellow with a sign up to 0.5 (5 m/s too fast), above that red and flashing with the
  original's period. A better colour comes only when it holds for 0.25 s. Where the route or the class has no speeds (Bathurst,
  Haruna) there is no lamp in either mode.
- **Place.** It moves with the minimap (section 6.9), never over the edge of the screen, and gives way to touch buttons
  (`Taken::beside`).

Tests: `corner_light.rs` (`the_default_is_the_original`: the original's light by its own rule at every severity, nothing else in
the world; the same words as the original's light; the shader compiles); `the_corner_light_stands_on_nothing` runs six shapes from
5:4 to 21:9, all events, five sizes, four margins, without buttons and with every way to steer.

### 6.12 Rival arrows (AUTHORED, row 843)

The second HUD switch that only the texts name is `osd_options_rival_arrow_toggle_title` (Rival Arrows). The port's arrows are in
`rival_arrows.rs` and `rival_arrows.wgsl`; the row stands on Screen Setup and in PC Settings > System, **off by default**
(`[osd] rival_arrows`). Off, nothing of it runs.

- **Who has one.** A rival with less than 6 m of free space to the player's car that the camera does not show (neither its middle nor
  its nose or tail at 60 % of their distance); the three nearest at most. The space is measured between the two bodies on the
  ground (`ai_driver::Extents`), the same in every direction. The arrow goes again at 6.6 m. Another player's car in a race for two counts
  like any other.
- **Where it stands.** In the rival's direction from the player's car, seen as the camera looks, so that looking back and the free look
  are right by themselves. Straight behind is the bottom middle, behind and to the side between there and the corner, beside the edge of
  the screen at middle height, half ahead higher on the side. It points at the rival. Nearer than 24 degrees to straight ahead
  there is none; it fades out over 8 degrees.
- **How strong.** Danger runs from 0 at 6 m to 1 at 1.5 m, or from 0 to 1 as the time to a touch at the present closing speed falls from
  1.6 to 0.6 s, whichever is more. Opacity goes from 35 % to 100 %, size from 60 % to 100 %, the colour from yellow to red in the
  upper 60 %.
- **The line (`Path`).** Two points for each degree. The outermost line lies at the edge of the screen or at the player's margins (section 6.9).
  From there the search comes in by 1 % steps towards the middle of the screen, never more than 2 steps a degree (4 or 8 where nothing else is free), and takes
  the line that stays furthest out and is clear of every group, touch button, the heat display and the port's line of keys. Smaller arrows (80, 60, 45 %) are
  taken where that keeps the line out of the middle. Where no line fits between the player's margins, it runs outside them. Then it is rounded off. With the HUD at 125 or 150 % on narrow screens
  (mostly 5:4 to 16:10), or with margins of 20 % on a 4:3 screen in a drift event, the gauges can close every way: there the smallest arrow's line lies on something, for as short a stretch as it can.
- **Several.** Each arrow takes room along the line (`spread`); the places are the nearest ones to the true directions in the same order, so
  they neither swap nor tremble. Rivals that have changed places by more than half an arrow make the further one's arrow fade and come again.
- **Steady.** Direction, danger and speed are smoothed by time (0.06, 0.12, 0.15 s), in the world, so that a turn of the camera shows at once. An arrow comes in
  0.12 s, stays 0.15 s after its rival has come into the picture, and goes in 0.2 s. A car with an arrow must come 10 % further into the picture to lose it.
- **Never** in the race intro, before GO, after the finish, in the replay, during a flashback, over a menu; not for cars that are out,
  for traffic, or for cars on another level (3 m). With the cursor on one of the HUD's rows in PC Settings three arrows show as a sample.

Tests: `rival_arrows.rs` (directions, free space, danger, one arrow round the car without a jump at 30, 60 and 144 pictures a second, no flicker at the
limit, two rivals that change places, looking back); `a_rival_arrow_goes_round_everything_without_a_jump` drives a car once round the player on six shapes from
5:4 to 21:9, all events, five sizes, four margins, two window heights, with the heat display, without buttons and with every way to steer.
