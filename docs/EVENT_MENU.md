# Event menu (Race Day)

18 October 2026, Claude Code (F414). Code: `crates/grid-app/src/event_menu.rs`. Launcher: `launchers/Play GRID.cmd`.

The owner picks the event inside the game instead of through one launcher per event. Race Day selection, Race Options and [Driver Assists](DRIVER_AIDS.md) stay in the menu app. Go To Race hands the configured race to the loader.

Labels: **[D]** read from shipped data; **[I]** interpretation; **AUTHORED** a choice of this port.

## Original structure and data

- Screen [D `system/states.bin`, decoded in the main checkout's `local/pause-menu/states.xml`]: `f_m_selectrace`, a `ScreenGarageFreeRaceSelect` with buttons `button_1`..`button_6`, glyphs discipline, car, track_select, track_type, laps, team. Continue is an overlay prompt bound to Select; there is no Continue item in the row flow. The `NEXT` link leads to `f_m_event_options` (`ScreenPreEventOptions`, Race Options), whose Back link targets the same selection screen.
- Strings [D `language/language_eng.lng`, read at run time]: title `free_race_menu_screen_title` (Race Day); rows `free_race_button_discipline` (Discipline), `free_race_button_car` (Car), `free_race_button_track_select` (Location), `free_race_button_track_type` (Route), `free_race_button_laps` (Laps), `free_race_button_time` (Time); `raceday_buttontext_to_race` (Continue). Disciplines, venues and layouts are `db_<name_string_id>` (for example `db_touring` Touring Cars, `db_donington` Donington Park, `db_donington_nat` National Circuit, `db_illegal_touge` Midnight Touge, `db_1_minute`).
- Data [D `database/database.bin`]:
  - `free_race_discipline` gives the disciplines in `sort_order`;
  - `free_race_restrictions` gives each discipline's cars and its `free_race_track_pool`;
  - the pool's `track_model` rows give the layouts (route folder from `folder_string`/`file_string`/`route_string`, venue from `track`);
  - `free_race_times` gives the Freestyle Drift times (whole minutes).
  `grid_tools::series::Series::from_database` reads every discipline this way.
- Nothing of it is committed: the app reads the user's own files.

## What the menu offers

The interactive list starts with installed database disciplines in `sort_order`.
Time Trial and Custom Race follow them. Our former entries Race and
Race - Dodge Viper are gone: a settings file that names them (`[event] type =
race` or `race_viper`) opens Custom Race with the same car and track and the
opponents in the player's car. A fresh full installation starts at Pro Tuned, Supra, Okutama
Grand Circuit. The port orders venues by first appearance in the pool and
layouts within a venue by `sort_order` then row id [I]. Names are localized
after ordering. Quick start by track still uses the first event in the route
listing, which puts the launcher modes first.

For database events the menu checks the pool, course type, required track
files and contiguous grid slots. It checks both ends of a road offered in
both directions. Circuit field sizes come from the individual pool row.
The Le Mans events use the largest roster of the offered cars; solo drift
rivals do not occupy driving slots. The historical AI survey remains a
test record, not a second filter on these pools. Eligibility is not a
promise that every AI entrant finishes.

| Discipline | Source | Routes | Cars | Rows |
|---|---|---|---|---|
| Custom Race | AUTHORED (`custom_race`) | every layout that can be driven, by the rule below | every raceable car, the packs' cars and the stock car `stk` | by the layout, see "Custom Race" |
| Time Trial | AUTHORED (`main_menu_time_trial_button_title`) | every layout with a lap | the cars of Custom Race | Laps (3) |
| Host a Race for Two, Join a Race for Two | AUTHORED (row 871, [ONLINE_RACE_PLAN.md](ONLINE_RACE_PLAN.md) section 9); not on phones | the circuits of Time Trial whose grid has two places | the cars of Custom Race; the joining player gets the host's car, track and laps | Laps 1–10 (3); joining: Host's Address, below Discipline |
| Pro Tuned, Touring Cars, GT1, GT2; since F457 also Prototype, Pro Muscle, Open Wheel, Club GT and Prestige | `free_race_discipline` | 76 per series | `Series::raceable_cars` | Laps (3); the field is the original's grid fill |
| Le Mans Series | `le_mans_series` (F409) | 5 | the series' raceable cars | Laps (3); the original's 15–17-car field; no longer experimental since F463 (`series::is_experimental` is false for every series, docs/SERIES.md) |
| 24 Hours of Le Mans | `Le_Mans` (F429, F430) | Circuit de la Sarthe (`route::LE_MANS`) | the discipline's raceable cars | Time (`free_race_times`), no Laps row: the original's free race sets the minutes and unlimited laps (0x646B70, F1369); race type 3, time-limited (docs/LE_MANS.md) |
| Drift Battle | `drift_battle` | 24 | the `drift_battle` pool's raceable drift cars (`Series::raceable_cars`, F768); the field is the original's grid fill | Laps (2), Opponents 1–7 (7, pool `max_cars` − 1) |
| Drift GP | `drift_gp` | 25 | the `drift_gp` pool's raceable drift cars (7, `Series::raceable_cars`) | Laps (2) |
| Freestyle Drift | `Free_Drift` | the four Yokohama arenas | the `Free_Drift` pool's raceable drift cars (7) | Time (`free_race_times`; 2 minutes AUTHORED default) |
| Midnight Touge | `illegal_touge` | 5 roads | Lacetti, then the pool's raceable cars | Random (default), Downhill or Uphill; one run (`discipline = midnight_touge`) |
| Pro Touge | `legal_touge` (F412) | 4 roads, then the launcher's extra Haruna 1 (AUTHORED) | Lacetti, then the pool's raceable cars | two runs, downhill then uphill (`discipline = pro_touge`) |
| Demolition Derby | `Demolition_D` (F421) | the Detroit stadium routes 8 and 9 (`route::DETROIT_STADIUM`, `_SHORT`) | the stock car `stk` | laps (6 [D]), opponents (11), `discipline = demolition_derby` (docs/DEMOLITION_DERBY.md) |

- The numbers in brackets are the counts with the owner's full installation (log line `drive_event_menu ... event=open types=...`).
- Race Options rows (docs/SCREEN_FLOW.md §3): Difficulty (Basic … Extreme, default Normal) on every type but Time Trial, and Grid Position (Front, Middle, Back, Random, default Random) on Race, the circuit series, Drift Battle, Le Mans and Demolition Derby. The original asks them on its Race Options screen; DRIG asks before the race process builds its grid. Saved as `[event] difficulty` and `[event] grid`.
- Not offered:
  - practice and the body-contact test drive: not events; their launchers stay.
- All three drift disciplines offer the raceable cars of their own pools. The two road disciplines also include the launcher's Lacetti (AUTHORED).
- A route or car whose folder is missing is left out. On the phone's data subset that leaves Race and Time Trial at Donington with the Lacetti. That subset has no `database/`, so the series and drift disciplines are absent, and venue and layout names fall back to folder names (AUTHORED).
- AUTHORED rows: Opponents (the original fills the grid from the pool), Direction (the original draws the direction, [Touge](TOUGE.md)) and the lap range 1–10 (the original's lap choices are not decoded). The Direction preference survives the race. Random draws once at launch, so a restart keeps the actual direction. The preview waits for a fixed choice before showing a direction-specific best.

### Custom Race

Any car on any track (owner, 30 December 2026). The original's disciplines keep
their own cars and tracks. What a layout offers comes from its own files
(`event_menu::course`), never from a list of names:

| Course | Rule | Event | Rows |
|---|---|---|---|
| Lap | `progress_track.xml` gives a lap, `ai_track.xml` a line | a race of up to 20 cars, as many as the grid holds | Laps, Opponents, Opponents' Cars |
| Road | a run from start to finish with an AI line | the one-run duel of Midnight Touge | Opponents (1), Opponents' Cars, Direction if both ways can be run |
| Drift area | a start place, but no direction of the two kinds above | the Freestyle run alone, with a score | Time |

- Opponents' Cars: Same class (`vehicle_class_id`, the default), Same car, or
  Mixed. The cars are drawn once at Go To Race, so a restart keeps the field.
  So are the drivers: the 16 `free_race_drivers` in a random order, then
  drivers with `can_be_hired` for a larger field, nobody twice.
- A car whose class has no brake lines on the route takes those of the listed
  class with the nearest brake statistics (`[ai] nearest_class = on`).
- The Opponents choice is kept when a smaller grid cannot hold it.
- Time offers the original's Freestyle minutes and "No time limit"
  (`[drive] time_limit = none`). Such a run ends with Retire from Race in the
  pause menu; it then finishes like a run whose time is up, with its score. No
  virtual rivals take part. `drift.xml` counts a slide only from 50 mph and 15
  degrees, so slow circles score nothing, as in the original.
- Reset Vehicle in a drift area puts the car back on its start place
  (`[drive] reset = start`). The areas' own progress lines are placeholders
  that lead through other parts of the docks: a reset along them places the
  car 18 to 460 m from the area's start.
- Haruna route 0 has no start grid for its second direction. `start_grid`
  builds one, for any route that lacks it: the slots of the other direction,
  at their distances from the start gate and their share of the road's width,
  before this direction's own start gate. The original's disciplines still
  read only the shipped grids, so their lists do not change.

### Which cars and classes the original opens

[V], static. The discipline list (`0x556B70` → `0x4E9950`) takes every
`free_race_discipline` row in `sort_order`; `0x5528C0` then drops each
discipline whose car list is empty. The car list (`0x5433A0` → `0x4E9B80`)
goes through the `free_race_restrictions` rows of the discipline and keeps a
car when both of these hold:

- `0x4D50B0` opens it: `career_rank_id` is at or below the player's licence in
  `career_region_id`, or at or below the International licence. `0x639150`
  never returns less than Rookie, so every rank 1 car is open in a new
  profile, whatever its region. The bonus `all_race_day` opens everything, and
  so does a car of the player's own or one unlocked by a bonus code.
- `count_towards_achievement` is set (not asked in `Le_Mans` and
  `le_mans_series`).

So a new profile has no Prototype, GT1, GT2 or Prestige: all their rows have
rank 2 or 3.
DRIG offers all of them.

### Player liveries

`IBLiveryCombo` (`0x543640` → `0x4EA3B0`) reads `vehicle_livery` in
resident table order for the selected `vehicle_id`. A positive
`limit_to_free_race_discipline` must match the selected discipline;
unrestricted stock entries do not apply in `Le_Mans` or `le_mans_series`.
Custom rows use the team-name gate and are retried as fallback when the
list is empty. This picker does not use the AI picker’s `not_in_free_race`
filter. Names resolve as `db_<livery_name_string_id>`.

DRIG offers that stock list for high-detail packages present in the
installation, followed by mod liveries. The Race Day choice still
stores numbered entries under `[event] livery`; `hero` and `user` are
additional values for the hero package and the shared team compositor.
Changing cars starts at 00 when available, otherwise at the first
admitted row. Changing discipline keeps the choice if it is valid.
The selected stock or hero package is used to build the player's car
on the track; the team entry uses the saved paint (or the authored
default when applicable). Installs without the full data keep the
existing plain and mod choices.

### Garage presentation

Hosted desktop Race Day uses the shared garage scene and camera loader.
The Career save selects the garage phase when present; a new profile uses
phase 1. Race Day requests `zone_01_sub` using the shared `subzone` style.

Race Day, Race Options and Driving Assists bind their titles and available
stock rows to the installed glyphs. Page transitions play the authored
enter/exit/Back events. The row gadgets animate focus, including the value
tint in the nested Race Day text gadget. Mouse hit areas follow the projected
row geometry. The bottom panel retains Live Video / Performance
Options and other port-only controls on their respective pages.

The selection page binds the original car and route cards. The car image
uses the chosen livery's named thumbnail. The route uses the selected
layout's `minimap_file_string`, matched without regard to ASCII case, and
displays only that layout's authored meshes over the route grid. Its top
mesh uses `fe3d_ramp`: vertex red is the ramp coordinate, and the saved
range, softness, colour and alpha control the fade. An unsupported optional
card material does not disable the page. A personal best is the fastest accepted lap for the selected layout,
direction and car. Changing livery does not change it. The game saves these
times with the lap count in `achievements/progress.json` (`lap_bests`, seconds).
The history boundary also covers accepted laps before retirement. Restarting
from Pause discards the attempt, and rewinding restores the accepted laps in
the checkpoint. The menu reloads the records when it reopens. The older solo
trial file is separate. A missing PB and the offline WR use the localized
no-record text.

On the Options page the Flashback allowance follows the selected difficulty,
using the same table as the in-race manager. A trial has no difficulty row.
The loading panel can also show the player's highest recorded speed, stored
in metres per second as `top_speed_mps` when an attempt enters history.
Unlike the lap record, this does not need a completed lap. The panel converts
it to the selected units and omits the fact if the rounded value is zero [I].

The flashback line belongs to the same stack as the rows (`stacker_top=options`),
so it moves up with them when Realistic Damage, Pro Mode and Head Camera are
hidden. Beside it stands the hidden "reputation" text in
`stacker_right=info_stack`; the line takes that place, and its number ends at the
rows' right edge [D]. The original's picture at 16:9 agrees: 1.1 row steps below
"Go to race" [M].

Race Day has no Continue row, as in the original: Select goes on from every row.
The first page's rows take the original's six plates in order (discipline, car,
track, route, laps or time, livery; then the rows the original does not have).
A longer list slides so that the chosen row keeps a neighbour on both sides, and
an arrow left of the first or last plate shows that there is more (AUTHORED).
The button prompts stand in the lower strip; the help line and a Race Options
row without a place in the garage stand below it, in the lower black bar (above
the touch buttons on a phone). Android, the separate
process fallback, shader warmup and installs without the full garage assets
show the whole page on that panel instead (`Menu::sheet`, the shared panel of
[OPTIONS_MENUS.md](OPTIONS_MENUS.md) section 8).

## Controls

- Keyboard, pad and touch go through the input layer's Menu actions: Up/Down choose a row, Left/Right change it, and Select on an event row continues to Race Options. Back from Options restores the setup's focus and choices; Back from Driver Assists returns to Options. From the top Race Day screen, Back opens the Exit Game prompt (`pc_exit_prompt_title`/`_subtitle`, Yes selected); when Race Day was opened from Main, Back returns to Main with its Race Day link selected. The desktop host retains the link across races and restores it when attaching the rebuilt garage. On a cold start, a covered 3D menu shows Loading and ignores selection until the reveal begins. A static menu over the cover can still be used while its backdrop warms up.
- Held directions repeat with the original's delays (0.35 s, then every 0.15 s).
- Mouse (AUTHORED): click a row to focus it, then click the focused row to change its value or activate it. A focused Main link, including Race Day on return, takes one click. The hit area follows the animated, localized label in Main and the moving controls in Race Day. The selection screen also has a clickable Continue row. Keyboard and controller actions take priority over a simultaneous click, so a press cannot carry over to the page just opened.
- Phone: the P11 menu zones (UP, DOWN, `<`, `>`, OK, BACK). A connected pad hides them (`device=auto`, P11b).

The 3D option rows use closed backplates (`null=pill`). Their underside can
draw after their face in the depth-independent front-end pass, hiding the
lit face and making the selected text hard to read. These parts use back-face
culling. Arrow symbols and text are separate, two-sided meshes. See
[F1608](../log/F1608.md).

## Saving

- On Go To Race the choice is saved in `<data dir>/settings.ini` `[event]` (`type`, `route`, `car`, `laps`, `opponents`, `time`, `direction`, `difficulty`, `grid`) with `settings::with_keys`. Only the menu reads `[event]`. The generated race profile carries the selected assists and skips the already-completed options once the race loads. Live Video / Performance Options remains available as a separate action; it opens the race-side controls.
- The menu also writes `<data dir>/event-menu.ini`, a settings profile with the same keys as the launchers' `settings/*.ini` for that event. The race reads it like a launcher profile.
- The asset test `every_launcher_event_is_offered_and_written_identically` checks every launcher profile except practice and body contacts (22 profiles, including Le Mans Series, Pro Touge and Demolition Derby): the catalog offers its event, and the menu's profile for it parses to the same settings. The one exception is Freestyle Drift: the launcher's 90 s is not one of the original's whole-minute times.

## Processes and Back to menu

For hosted drift and Pro Touge, Results reads the assigned livery's vehicle
and resolves its model through the same language table as selection. The
player team comes from the first matching named event driver, with the
livery's own name as fallback (`0x51D360`). A custom team livery without
a matching record uses the no-team label.

The race set-up (track, cars, AI, collision) is about 1,200 lines in `race_app`, and winit allows one event loop per process. The desktop front end therefore runs each screen as its own Bevy app under one host app that owns the window and the event loop (docs/FRONT_END_FLOW.md section 5).

- **Desktop:** `grid-app --menu` runs the menu, a loading screen and the race in one process and one window. Each screen is built on a background thread while the loading screen shows, and dropped when the window moves on. The exit codes below drive it: the menu's 20 (Continue, the profile is written) builds the race with `--settings <data dir>/event-menu.ini --from-menu`, and the race's 21 (back to menu) builds the menu. Any other exit, such as closing the window or Yes on the menu's Exit Game prompt, ends the process with that code. `--game-root`, `--data-dir` and `--settings` are passed on. `launchers/Play GRID.cmd` runs it.
- **Desktop, older supervisor:** `GRID_FRONT_END=processes` keeps one process per screen. The supervisor runs `grid-app --menu-screen` (exit code 20 = Continue), then `grid-app --settings <data dir>/event-menu.ini --from-menu`; exit code 21 runs the menu again. The leaving process stays black with "Loading" until the next one shows its first frame (the hand-off, docs/SCREEN_FLOW.md section 2.2). A launcher race that leaves to the menu also uses this supervisor, because its process already had its event loop (see Back to menu below).
- **Android:** no command line and no child processes. The app runs the same one-window host as the desktop's `grid-app --menu` in its one activity (`MainActivity`, front_end_host.rs, docs/FRONT_END_FLOW.md section 5, F1025): the menu, Loading and the race are apps the host attaches in turn, Continue (20) builds the race with `--settings <data dir>/event-menu.ini --from-menu` and Back to menu (21) builds the menu again, all in the same process. Yes on the menu's Exit Game prompt ends the host with code 0; `main` then calls `Activity.finishAndRemoveTask()` (android.rs `finish`, F1027; before it the activity stayed on a dead surface) and the finishing activity ends its process (`onDestroy`, before `super.onDestroy()`: GameActivity's native destroy waits for the game thread, which the Bevy loop never ends; F1019). Until F1025 each screen was its own activity start: Continue wrote a marker `<data dir>/event-menu.go` and `MainActivity.relaunch()` restarted the process through `RelaunchActivity` (F1018, F1019); a marker an older build left is now removed at start. The native library still cannot start twice in one process, so `MainActivity` is `singleTask` (a second launcher start brings the running game to the front) and `LauncherActivity` hands a start that reaches a process whose game already ran and whose activity is gone to `RelaunchActivity` (own process `:relaunch`), which ends that process, waits until the activity manager no longer lists it (it must not look at `/proc/<pid>`: hidden from other processes of a release APK, F1019) and opens `LauncherActivity` again. `[front_end] event_menu = off` restores the old direct start with `settings.ini`'s own event.
- **Back to menu:** a race started from the menu leaves to the menu where it used to close the app: results Continue and Exit, Retire from the wreck screen, Retire from Race without results, and Finish Test Drive. This matches the original, whose results Continue (`end_race_finish_race`) returns to its front end (docs/RACE_HUD.md "Post-race"). A windowed race started by a launcher now leaves to the event menu too (unless `[front_end] event_menu = off`): `main` opens the supervisor in the same process once the race app is gone (docs/SCREEN_FLOW.md section 2.3).
- Log lines: `drive_event_menu version=1 event=open|go|quit|back_to_menu|go_failed`.
- Unattended checks (desktop diagnostics, the build gate's `menu-default` run, docs/TOOLCHAIN.md "Build gate"): `GRID_MENU_AUTO=TICKS` makes the menu press Continue after 3 s with its current choice, and the front end adds `--drive-ticks TICKS` to the race, so `GRID_AUTOPILOT` drives. From round `GRID_MENU_AUTO_RACES` (default 1) on, the menu quits without the Exit Game prompt, so a run with `GRID_RESULTS_CONTINUE` ends by itself (`tools/menu_loop_smoke.ps1`). The supervisor passes the round as `GRID_MENU_ROUND`; the one-window host counts it itself. Without the variable nothing changes.

- `GRID_MENU_DRIVE_TICKS=TICKS` (developer builds) adds the race tick limit
  for `GRID_AUTOPILOT` without pressing Continue or Back in the menu.
  `GRID_MENU_AUTO` takes precedence when both are set. The `--finish` run of
  `tools/race_day_window_check.py` uses the menu keys to start a second
  series after the first race's finish, replay and Results. Both starts
  use the AI's driving aids; the checker verifies the player's 25% traction
  control choice in the generated race profile. The default manual run
  checks the same setting on the live car. `--first-visit` checks the
  default event without seeding an `[event]` section.
  `--history` explicitly enables progress recording for a scripted drive
  in an isolated data directory. It checks Pause Restart, retirement after
  an accepted lap, Results Restart, a two-lap finish and the saved records.
  `--paired natural`, `--paired skip` and `--paired retire` drive a two-leg
  Pro Touge fixture through Main. Each checks both boards, the first Replay,
  direction-specific records and the final handoff. The first two compare
  the displayed times to the combined counters and check the exit fade.
  The third retires on the reverse leg and rejects a combined scene.
  `--field derby` retires early in a full stadium field and checks the
  estimated lap times. `--field derby-finish` and `--field derby-long-finish`
  check the grid run-up, first accepted lap, replay and Results on each layout.
  `--field endurance` and `--field series` compare the timed and lap-based
  class tables. `--field endurance-finish` runs the full 12 minutes (allow
  35 minutes of wall time), including the day clock and class ranks.
  `--field downhill-finish` and `--field uphill-finish` check a single
  Midnight run and its direction-specific record. `--field midnight-random`
  checks the seeded draw, saved preference and retirement on another road.
  `--field solo` checks
  retirement without opponents. Each case checks the saved lap count
  and returns to Main in the original window.
  A wreck or disqualification while waiting for a lap fails at the terminal
  event. The first Results capture must show the expected table.
  To check cold Vulkan presentation, run `--first-visit` and the default
  two-race smoke with `WGPU_VALIDATION=1` and `VK_LAYER_PATH` pointing to the
  Vulkan SDK `Bin` directory. The checker requests debug and loader output,
  checks that the Khronos layer loaded on Vulkan, and rejects validation
  errors even if all the menu transitions worked.

## Checks

- [V] Unit tests in `event_menu::tests`:
  - without a database only Race and Time Trial remain, and the phone subset leaves Donington and the Lacetti;
  - the menu opens on Continue and follows the original's button order;
  - Location and Route cycle; the Race profile equals `settings/race.ini`;
  - `[event]` round-trips through `with_keys` and keeps other text;
  - the asset test over all launcher profiles (above).
- [V] Desktop, owner's installation, release build, keystrokes and screenshots in the worktree's `local/event-menu/`:
  - the menu opens with 12 disciplines;
  - Time Trial with 1 lap → Continue → Race Options → Go To Race → pause → Retire from Race → Yes → results → Continue → the menu again, showing the saved 1-lap choice;
  - two mouse clicks changed Discipline to Pro Tuned;
  - Escape closed the menu and the supervisor;
  - a saved Le Mans Series choice → Continue (mouse) → the race process built the original's 15-car field (`drive_series ... opponents=14`) and opened Race Options; the experimental flag reached it;
  - with `[input] touch = on` and `device = keyboard` the P11 menu zones show; with `device=auto` the connected pad hides them, as P11b intends.
- [V] `cargo ndk … clippy --release --lib -p grid-app -- -D warnings` clean.
- [O] Phone (F1025, Xiaomi 13 Ultra): the touch menu by finger, Continue, the race's Back to menu, a second Continue, Home and resume on the menu and the race, all in one process; the menu's Back did nothing on Android then and the system Back key did not leave it either (fixed in F1027: see Controls; on the phone the system Back key now opens and closes Exit Game, opens and closes the race's pause menu, and Yes ends the process and its recent-apps task, with a fresh process on the next start). The Drift, other series and touge events were not started from the menu in a window. Their profiles equal the launchers' (asset test), and the launchers run (F408, F409, F412).
