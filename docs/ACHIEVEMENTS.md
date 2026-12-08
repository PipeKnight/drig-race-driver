# DRIG achievements and the Xbox 360 reference

The Xbox 360 release has 50 base achievements (1,000 G) and four more in the 8 Ball Pack
(100 G). The [complete GameFAQs list](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements)
and [TrueAchievements list](https://www.trueachievements.com/game/grid-xbox-360/achievements)
provide the original titles and conditions. Numbers below follow GameFAQs, which makes it
possible to compare each item with the reference and identify the original titles.
Where summaries differ, use the more specific conditions as research leads rather than as
verified trigger logic.

## Xbox 360 reference and DRIG events

The Xbox numbers follow the GameFAQs list order. Each **Xbox** link opens the original title and
condition in that list, and each **Icon** link points to its image reference. The artwork can also
be browsed in the [XboxAchievements gallery](https://www.xboxachievements.com/game/race-driver-grid/achievements/)
or the [Exophase listing](https://www.exophase.com/game/grid-xbox-360/achievements/).

The first 50 entries are from the base game (1,000 G). Entries 51–54 are from the 8 Ball Pack
(100 G). Xbox gamerscore and RecompLauncher points use separate scales. The three implemented
events are in the [RecompLauncher test set](recomplauncher-achievements.json). Planned event
names and titles are for DRIG's implementation. Format 1 of RecompLauncher displays a standard
star for each achievement. See the [upload and test guide](RECOMPLAUNCHER_ACHIEVEMENTS.md).

| Xbox | DRIG title | DRIG event | Xbox G | Unlock condition | DRIG status or dependency | Xbox icon |
|---:|---|---|---:|---|---|---|
| [1](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=Spin%20%26%20Win) | Spin Recovery | `win-after-full-spin` | 10 | Win after spinning a full turn | Planned. Orientation history and classified win | [Icon](https://gamefaqs.gamespot.com/a/achievement/47717/1.png) |
| [2](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=Airborne) | One Second Clear | `airtime-one-second` | 15 | Stay off the ground for longer than a second | Planned. Wheel contact timer | [Icon](https://gamefaqs.gamespot.com/a/achievement/47717/2.png) |
| [3](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=Road%20Block) | Chain Reaction | `multi-car-pileup` | 10 | Take part in a multi-car pileup | Planned. Group collision by time and participants | [Icon](https://gamefaqs.gamespot.com/a/achievement/47717/3.png) |
| [4](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=Car%20Wreck) | Beyond Repair | `severe-car-damage` | 5 | Cause severe damage to the player car | Planned. Confirm damage threshold | [Icon](https://gamefaqs.gamespot.com/a/achievement/47717/4.png) |
| [5](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=Combo%20King) | Fifty Deep | `drift-chain-50` | 20 | Reach a 50× drift chain | Planned. Combo counter | [Icon](https://gamefaqs.gamespot.com/a/achievement/47717/5.png) |
| [6](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=Gotta%20Drive%20%27Em%20All) | Full Garage Tour | `drive-base-roster` | 30 | Drive the full original car roster | Planned. Per-car history and confirmed base roster | [Icon](https://gamefaqs.gamespot.com/a/achievement/47717/6.png) |
| [7](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=Driver%20for%20Hire) | Three Regions, Three Teams | `race-for-teams-in-every-region` | 10 | Drive for a team in every region | Planned. Career offers and region IDs | [Icon](https://gamefaqs.gamespot.com/a/achievement/47717/7.png) |
| [8](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=When%20Will%20I%20Be%20Famous%3F) | Hall of Fame Debut | `enter-hall-of-fame` | 20 | Enter a Hall of Fame ranking | Planned. Career rankings | [Icon](https://gamefaqs.gamespot.com/a/achievement/47717/8.png) |
| [9](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=Global%20License) | International Clearance | `unlock-global-license` | 20 | Unlock the license above the regional tiers | Planned. Career license transition | [Icon](https://gamefaqs.gamespot.com/a/achievement/47717/9.png) |
| [10](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=New%20Kid%20on%20the%20Block) | New Kid on the Block | `first-classified-finish` | 5 | Finish a first race | Implemented for ordinary circuit races | [Icon](https://gamefaqs.gamespot.com/a/achievement/47717/10.png) |
| [11](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=First%20Wheels) | Keys in Hand | `first-career-car-purchase` | 5 | Purchase a first vehicle | Planned. Career transaction | [Icon](https://gamefaqs.gamespot.com/a/achievement/47717/11.png) |
| [12](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=Full%20Rep) | Maximum Reputation | `max-race-reputation` | 10 | Maximize reputation in a race | Planned. Career payout and difficulty; confirm difficulty requirement | [Icon](https://gamefaqs.gamespot.com/a/achievement/47717/12.png) |
| [13](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=Corporate%20Power) | Sponsor Roster Filled | `fill-sponsor-slots` | 10 | Fill the sponsorship slots | Planned. Career sponsorship state | [Icon](https://gamefaqs.gamespot.com/a/achievement/47717/13.png) |
| [14](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=Stick%20Shift) | Manual Mode Victory | `win-with-manual-gears` | 10 | Win with manual shifting | Planned. Classification and gearbox setting for the run | [Icon](https://gamefaqs.gamespot.com/a/achievement/47717/14.png) |
| [15](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=Gentleman%20Driver) | Contact-Free Event Win | `win-event-without-rival-contact` | 30 | Win a whole event without touching rivals | Planned. Event result and contacts across rounds | [Icon](https://gamefaqs.gamespot.com/a/achievement/47717/15.png) |
| [16](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=Hard%20Charger) | Twelfth to First | `win-from-last-in-twelve-car-grid` | 20 | Win a twelve-car race from the last grid slot | Planned. Starting slot and classified win | [Icon](https://gamefaqs.gamespot.com/a/achievement/47717/16.png) |
| [17](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=High%20Mileage) | One Car, 750 Miles | `drive-750-miles-in-one-car` | 30 | Cover 750 mi in one vehicle | Planned. Per-car odometer | [Icon](https://gamefaqs.gamespot.com/a/achievement/47717/17.png) |
| [18](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=Short%20Haul) | Across 500 Miles | `drive-500-miles-total` | 30 | Cover 500 mi across vehicles | Planned. Total odometer | [Icon](https://gamefaqs.gamespot.com/a/achievement/47717/18.png) |
| [19](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=Long%20Haul) | Across 1,000 Miles | `drive-1000-miles-total` | 40 | Reach 1,000 mi total | Planned. Total odometer | [Icon](https://gamefaqs.gamespot.com/a/achievement/47717/19.png) |
| [20](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=Head%202%20Head) | First Duel Victory | `first-career-head-to-head-win` | 30 | Win the first head-to-head contest | Planned. Career event subtype and classification | [Icon](https://gamefaqs.gamespot.com/a/achievement/47717/20.png) |
| [21](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=Hire%20%26%20Fire) | Teammate Upgrade | `hire-higher-ranked-teammate` | 10 | Upgrade to a better-ranked teammate | Planned. Compare contracts at the recruitment transition | [Icon](https://gamefaqs.gamespot.com/a/achievement/47717/21.png) |
| [22](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=Flashback%20%26%20Win) | Flashback & Win | `flashback-circuit-win` | 5 | Recover with Flashback and go on to win | Implemented for ordinary circuit races | [Icon](https://gamefaqs.gamespot.com/a/achievement/47717/22.png) |
| [23](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=Keep%20Rolling) | Twenty Rollovers | `roll-over-20-times` | 10 | Accumulate twenty rollovers | Planned. Debounced rollover count | [Icon](https://gamefaqs.gamespot.com/a/achievement/47717/23.png) |
| [24](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=Sunday%20Drivers) | A Lap Ahead | `win-a-lap-clear` | 30 | Finish a full lap ahead of the field | Planned. Race progress at finish | [Icon](https://gamefaqs.gamespot.com/a/achievement/47717/24.png) |
| [25](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=You%20Again%3F) | Put a Rival a Lap Down | `lap-a-rival` | 20 | Put a competitor a lap down | Planned. Progress comparison during live racing | [Icon](https://gamefaqs.gamespot.com/a/achievement/47717/25.png) |
| [26](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=Last%20Man%20Standing) | Derby Survivor | `win-demolition-derby` | 20 | Outlast all rivals in the derby | Planned. Derby elimination and event result | [Icon](https://gamefaqs.gamespot.com/a/achievement/47717/26.png) |
| [27](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=Le%20Mans%20Rookie) | Le Mans Finisher | `finish-le-mans-endurance` | 15 | Finish a Le Mans 24-hour event | Planned. Le Mans event completion | [Icon](https://gamefaqs.gamespot.com/a/achievement/47717/27.png) |
| [28](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=Keep%20Drifting) | Five-Second Slide | `drift-five-seconds` | 10 | Keep a drift going for five seconds | Planned. Continuous drift duration | [Icon](https://gamefaqs.gamespot.com/a/achievement/47717/28.png) |
| [29](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=Filthy%20Rich) | Murciélago Within Reach | `afford-murcielago-gtr` | 25 | Afford the Murciélago GTR | Planned. Career bank balance and new-car price | [Icon](https://gamefaqs.gamespot.com/a/achievement/47717/29.png) |
| [30](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=Power%20Seller) | Sell for a Profit | `sell-car-for-profit` | 25 | Make a profit on a vehicle sale | Planned. Actual purchase and sale prices | [Icon](https://gamefaqs.gamespot.com/a/achievement/47717/30.png) |
| [31](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=Globe%20Hopper) | Every Venue | `race-at-every-venue` | 30 | Race at all venues | Planned. Venue set and career/race history | [Icon](https://gamefaqs.gamespot.com/a/achievement/47717/31.png) |
| [32](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=Top%20of%20the%20Tree) | Lead the Driver Standings | `lead-career-driver-standings` | 35 | Lead the individual career rankings | Planned. Driver standings | [Icon](https://gamefaqs.gamespot.com/a/achievement/47717/32.png) |
| [33](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=Top%20of%20Team%20Leaderboard) | Lead the Team Standings | `lead-career-team-standings` | 35 | Lead the team rankings | Planned. Team standings | [Icon](https://gamefaqs.gamespot.com/a/achievement/47717/33.png) |
| [34](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=Record%20Breaker) | Okatama Under 1:30 | `okatama-full-under-90-seconds` | 10 | Go below 1:30 on the full Okatama layout | Planned. Exact route and legal lap time | [Icon](https://gamefaqs.gamespot.com/a/achievement/47717/34.png) |
| [35](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=Seasoned%20Pro) | Complete Trophy Cabinet | `win-all-career-event-trophies` | 30 | Win the complete set of event trophies | Planned. Career event flags and scope | [Icon](https://gamefaqs.gamespot.com/a/achievement/47717/35.png) |
| [36](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=City%20Slicker) | Every City Circuit | `race-at-every-city-venue` | 20 | Race at each city venue | Planned. City venue set and race history | [Icon](https://gamefaqs.gamespot.com/a/achievement/47717/36.png) |
| [37](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=1st%20and%202nd%20at%20Global) | Global Team One-Two | `finish-team-one-two-at-global-tier` | 25 | Put both teammates in the top two at the global tier | Planned. Career tier and team results | [Icon](https://gamefaqs.gamespot.com/a/achievement/47717/37.png) |
| [38](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=Hot%20Lap) | Beat the Benchmark | `beat-authored-lap-benchmark` | 20 | Beat the benchmark lap | Planned. Authored benchmark and valid lap | [Icon](https://gamefaqs.gamespot.com/a/achievement/47717/38.png) |
| [39](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=Speed%20Demon) | 200 mph in Career | `career-reach-200-mph` | 10 | Reach 200 mph in a career race | Planned. Validated player speed and career mode | [Icon](https://gamefaqs.gamespot.com/a/achievement/47717/39.png) |
| [40](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=Touge%20King) | Highest-Difficulty Touge Win | `win-touge-on-highest-difficulty` | 20 | Win Touge on the highest difficulty | Planned. Two-run classification and difficulty | [Icon](https://gamefaqs.gamespot.com/a/achievement/47717/40.png) |
| [41](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=Back%20To%20Front) | Win in Reverse | `win-crossing-line-in-reverse` | 10 | Take the finish in reverse while leading | Planned. Signed vehicle speed/gear and position at crossing | [Icon](https://gamefaqs.gamespot.com/a/achievement/47717/41.png) |
| [42](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=Winning%20Streak) | Clean Sweep of Rounds | `win-every-event-round` | 15 | Win all rounds of a multi-race event | Planned. Per-round classifications | [Icon](https://gamefaqs.gamespot.com/a/achievement/47717/42.png) |
| [43](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=Le%20Mans%20Legend) | Le Mans Pro Victory | `win-le-mans-in-pro-mode` | 30 | Win the Le Mans endurance race in Pro Mode | Blocked on Pro Mode. Le Mans result and Pro Mode support | [Icon](https://gamefaqs.gamespot.com/a/achievement/47717/43.png) |
| [44](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=First%20Win%21) | First Win! | `first-circuit-win` | 10 | Take a first race victory | Implemented for ordinary circuit races | [Icon](https://gamefaqs.gamespot.com/a/achievement/47717/44.png) |
| [45](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=Team%20Win) | Team's First Event Win | `first-career-team-event-win` | 20 | Secure the team's first event victory | Planned. Career team result | [Icon](https://gamefaqs.gamespot.com/a/achievement/47717/45.png) |
| [46](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=Online%20Elite) | Elite Online Rank | `reach-elite-online-rank` | 30 | Reach Elite in ranked online racing | Blocked on multiplayer. Requires a DRIG multiplayer ranking equivalent | [Icon](https://gamefaqs.gamespot.com/a/achievement/47717/46.png) |
| [47](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=Online%20Legend) | Online Ranking Summit | `reach-top-online-rank` | 50 | Reach the top rank online | Blocked on multiplayer. Requires a DRIG multiplayer ranking equivalent | [Icon](https://gamefaqs.gamespot.com/a/achievement/47717/47.png) |
| [48](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=Beat%20Codies) | Defeat a Marked Rival | `beat-marked-online-opponent` | 30 | Defeat a developer or a player who inherited the marker | Blocked on multiplayer. Requires multiplayer and a new lineage design | [Icon](https://gamefaqs.gamespot.com/a/achievement/47717/48.png) |
| [49](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=First%20Xbox%20LIVE%20Win) | Ranked Win Debut | `first-ranked-online-win` | 10 | Record a first ranked online win | Blocked on multiplayer. Requires ranked multiplayer | [Icon](https://gamefaqs.gamespot.com/a/achievement/47717/49.png) |
| [50](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=Five%20Xbox%20LIVE%20Wins) | Five Ranked Victories | `five-ranked-online-wins` | 30 | Log five ranked online wins | Blocked on multiplayer. Requires ranked multiplayer | [Icon](https://gamefaqs.gamespot.com/a/achievement/47717/50.png) |
| [51](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=Drift%20Master) | 8 Ball: 99× Combo | `8-ball-drift-chain-99` | 25 | Reach a 99× drift chain in an 8 Ball Pack vehicle | Planned, 8 Ball Pack. DLC vehicle IDs and combo counter | [Icon](https://gamefaqs.gamespot.com/a/achievement/47717/51.png) |
| [52](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=Gas%20Guzzler) | 8 Ball: 250 Miles in One Car | `8-ball-drive-over-250-miles-in-one-car` | 25 | Cover more than 250 mi in one car from that pack | Planned, 8 Ball Pack. DLC vehicle IDs and per-car odometer | [Icon](https://gamefaqs.gamespot.com/a/achievement/47717/52.png) |
| [53](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=Clean%20Passing) | 8 Ball: Clean Win from the Back | `8-ball-clean-win-from-last` | 25 | Win from the rear in a pack car while driving cleanly | Planned, 8 Ball Pack. DLC vehicle, starting slot, contacts and result | [Icon](https://gamefaqs.gamespot.com/a/achievement/47717/53.png) |
| [54](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=Jack%20of%20All%20Trades) | 8 Ball: Online Roster Sweep | `8-ball-win-online-in-every-car` | 25 | Win online in every vehicle from the pack | Blocked on multiplayer. Requires multiplayer and the DLC roster | [Icon](https://gamefaqs.gamespot.com/a/achievement/47717/54.png) |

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
