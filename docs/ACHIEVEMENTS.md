# DRIG achievements and the Xbox 360 reference

The Xbox 360 release has 50 base achievements (1,000 G) and four more in the 8 Ball Pack
(100 G). The [complete GameFAQs list](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements)
and [TrueAchievements list](https://www.trueachievements.com/game/grid-xbox-360/achievements)
provide the original titles and conditions. Numbers below follow GameFAQs, which makes it
possible to compare each item with the reference and identify the original titles.
Where summaries differ, use the more specific conditions as research leads rather than as
verified trigger logic.

| No. | Reference milestone | DRIG evidence or dependency |
|---:|---|---|
| 1 | Win after spinning a full turn | Orientation history and classified win |
| 2 | Stay off the ground for longer than a second | Wheel contact timer |
| 3 | Take part in a multi-car pileup | Group collision by time and participants |
| 4 | Cause severe damage to the player car | Confirm damage threshold |
| 5 | Reach a 50× drift chain | Combo counter |
| 6 | Drive the full original car roster | Per-car history and confirmed base roster |
| 7 | Drive for a team in every region | Career offers and region IDs |
| 8 | Enter a Hall of Fame ranking | Career rankings |
| 9 | Unlock the license above the regional tiers | Career license transition |
| 10 | Finish a first race | Initial DRIG milestone, ordinary circuit races |
| 11 | Purchase a first vehicle | Career transaction |
| 12 | Maximize reputation in a race | Career payout and difficulty; confirm difficulty requirement |
| 13 | Fill the sponsorship slots | Career sponsorship state |
| 14 | Win with manual shifting | Classification and gearbox setting for the run |
| 15 | Win a whole event without touching rivals | Event result and contacts across rounds |
| 16 | Win a twelve-car race from the last grid slot | Starting slot and classified win |
| 17 | Cover 750 mi in one vehicle | Per-car odometer |
| 18 | Cover 500 mi across vehicles | Total odometer |
| 19 | Reach 1,000 mi total | Total odometer |
| 20 | Win the first head-to-head contest | Career event subtype and classification |
| 21 | Upgrade to a better-ranked teammate | Compare contracts at the recruitment transition |
| 22 | Recover with Flashback and go on to win | Implemented for ordinary circuit races |
| 23 | Accumulate twenty rollovers | Debounced rollover count |
| 24 | Finish a full lap ahead of the field | Race progress at finish |
| 25 | Put a competitor a lap down | Progress comparison during live racing |
| 26 | Outlast all rivals in the derby | Derby elimination and event result |
| 27 | Finish a Le Mans 24-hour event | Le Mans event completion |
| 28 | Keep a drift going for five seconds | Continuous drift duration |
| 29 | Afford the Murciélago GTR | Career bank balance and new-car price |
| 30 | Make a profit on a vehicle sale | Actual purchase and sale prices |
| 31 | Race at all venues | Venue set and career/race history |
| 32 | Lead the individual career rankings | Driver standings |
| 33 | Lead the team rankings | Team standings |
| 34 | Go below 1:30 on the full Okatama layout | Exact route and legal lap time |
| 35 | Win the complete set of event trophies | Career event flags and scope |
| 36 | Race at each city venue | City venue set and race history |
| 37 | Put both teammates in the top two at the global tier | Career tier and team results |
| 38 | Beat the benchmark lap | Authored benchmark and valid lap |
| 39 | Reach 200 mph in a career race | Validated player speed and career mode |
| 40 | Win Touge on the highest difficulty | Two-run classification and difficulty |
| 41 | Take the finish in reverse while leading | Signed vehicle speed/gear and position at crossing |
| 42 | Win all rounds of a multi-race event | Per-round classifications |
| 43 | Win the Le Mans endurance race in Pro Mode | Le Mans result and Pro Mode support |
| 44 | Take a first race victory | Initial DRIG milestone, ordinary circuit races |
| 45 | Secure the team's first event victory | Career team result |
| 46 | Reach Elite in ranked online racing | Requires a DRIG multiplayer ranking equivalent |
| 47 | Reach the top rank online | Requires a DRIG multiplayer ranking equivalent |
| 48 | Defeat a developer or a player who inherited the marker | Requires multiplayer and a new lineage design |
| 49 | Record a first ranked online win | Requires ranked multiplayer |
| 50 | Log five ranked online wins | Requires ranked multiplayer |
| 51 | Reach a 99× drift chain in an 8 Ball Pack vehicle | DLC vehicle IDs and combo counter |
| 52 | Cover more than 250 mi in one car from that pack | DLC vehicle IDs and per-car odometer |
| 53 | Win from the rear in a pack car while driving cleanly | DLC vehicle, starting slot, contacts and result |
| 54 | Win online in every vehicle from the pack | Requires multiplayer and the DLC roster |

## Current implementation

Classified circuit results in Race Day and GRID World currently drive three local milestones.
The flow requires an actual classified finish against opponents and excludes scripted or
autopilot sessions. DRIG records each first unlock under the active data directory, logs
it, and shows its title at the end of the race. A Flashback victory requires that the
player spend a rewind charge and then win. A live check on 7 December 2026 (see the log
entry "Live race check of the first DRIG achievements") unlocked all three in real Race Day
races and showed none of them again in a later race. The check uses the diagnostics switch
`GRID_ACHIEVEMENTS_CHECK=1` (docs/SETTINGS.md), which lets an autopilot race count as a
player race; without it, scripted and autopilot races still unlock nothing.

| Xbox reference | DRIG title | DRIG event ID |
|---:|---|---|
| 10 | New Kid on the Block | `first-classified-finish` |
| 44 | First Win! | `first-circuit-win` |
| 22 | Flashback & Win | `flashback-circuit-win` |

The event IDs are stable DRIG identifiers. The display titles come from the original Xbox
reference above. The initial trigger scope is ordinary circuit races. Other disciplines
should be added after checking where the original grants credit.

## Implementation plan

### 1. Confirm the rules and track the evidence

Keep the numbered Xbox list as the completeness checklist. For each row, record the allowed
modes, required difficulty or DLC, the event that checks the condition, and the evidence.
When public guides disagree, verify against the original before claiming parity. Good first
cases are the difficulty requirement for 12, the classification requirement for 41, and the
Pro Mode requirement for 43. Use the actual trigger boundary when possible, such as a saved
career transaction, the final result of a two-run event, or one eligible lap. Mark each row
as mapped, implemented, or verified. Mark rows blocked by missing game modes explicitly.

### 2. Add the offline milestones in batches

| Batch | Xbox rows | Implementation and acceptance check |
|---|---|---|
| Results and laps | 10, 14, 16, 20, 22, 24–27, 34, 38, 40, 41, 43, 44 | Read final classifications, lap results, event types and eligibility. Cover real finishes, retirements, disqualifications, late estimates and multi-round events. Keep the current three as the first regression baseline. |
| Driving telemetry | 1–5, 15, 23, 28, 39 | Count player contacts, drift chains, airtime, rollovers and speed from simulation events. Test edge thresholds, multiple contacts in one pileup, and overlap between a restart, a rewind and committed results. |
| Career transactions and standings | 7–9, 11–13, 21, 29, 30, 32, 33, 35, 37, 42, 45 | Read career changes when they commit. Test contract replacements, payouts, interrupted events, duplicate result processing, and reopening an existing career. |
| Long-term progress | 6, 17–19, 31, 36 | Track distance by car and visits by stable venue ID. Define the base roster and venue set from the supported game data. Test variant editions, unit conversion, reloads and repeated trips. |
| 8 Ball Pack | 51–53 | Detect the player-provided DLC content and verify DLC car IDs. Run positive and negative cases with the base game, with the add-on, and with an incomplete add-on installation. |
| Multiplayer-dependent | 46–50, 54 | Design DRIG's equivalents once ranked multiplayer and durable results exist. Keep these out of offline completion until their prerequisites are available. |

Record inputs at the subsystem that owns the fact. Race results, career saves and drift
state are separate sources. Accumulate per-race facts only for the active attempt and
commit long-term progress at a defined boundary. Verify how the original treats distance,
contacts and other counters during Flashback before choosing whether to rewind those facts
or keep a run-level total.

### 3. Add persistence and a player-facing collection

Keep the existing three IDs stable so a later build can import the current unlock files.
Persist unlocks and progress under the active player data directory with a versioned format,
safe updates and duplicate protection. Add a collection screen with descriptions, locked
and earned states, progress for counters, and separate base-game and add-on groups. Check
that a brand-new player, a player with existing unlocks and a player with an older career
can all open the screen. Define and test the policy for retroactive credit before offering it.
The existing end-of-race notifications should stay tied to new unlocks.

### 4. Integrate with RecompLauncher

Use the [Recomp Achievements event format](https://github.com/elripalda/RecompAchievements/blob/main/docs/SPEC.md).
The first three events are mapped in the [RecompLauncher list](recomplauncher-achievements.json).
Confirm the first compatible release in the hub after testing the integration.
Keep the engine's unlock logic and local save independent of the launcher. Forward eligible
live events when a launcher session is active, and handle an absent or disconnected launcher
without interrupting play or losing the local unlock. Imported or historical progress
needs explicit behavior, distinct from a new live ranked unlock. Exercise a test list on
supported desktop builds before requesting publication. Verify SDK license compatibility
with DRIG before vendoring any implementation.
The owner's steps for uploading the list to the RecompStore hub are in
[RECOMPLAUNCHER_ACHIEVEMENTS.md](RECOMPLAUNCHER_ACHIEVEMENTS.md).

### 5. Verify before calling a batch complete

Exercise the unlock, the closest failure case, the duplicate case, and persistence after
relaunch. Include real races for eligibility and presentation. Run the core tests on
Windows, Linux and macOS and check Android's local save/UI path separately. For the
RecompLauncher adapter, also verify with a launcher session, without one, and with a
disconnection. A row is verified once its observed DRIG result agrees with the recorded
reference conditions in the claimed scope.
