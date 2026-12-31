# DRIG achievements and the Xbox 360 reference

The Xbox 360 release has 50 base achievements (1,000 G) and four more in the 8 Ball Pack
(100 G). The [complete GameFAQs list](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements)
and [TrueAchievements list](https://www.trueachievements.com/game/grid-xbox-360/achievements)
provide the original titles and conditions. Numbers below follow GameFAQs, which makes it
possible to compare each item with the reference and identify the original titles.
Where summaries differ, use the more specific conditions as research leads rather than as
verified trigger logic.

## Xbox 360 reference and DRIG events

The numbers, titles, descriptions, and original PNGs follow the GameFAQs page. See the
[CSV with image URLs and checksums](gamefaqs-achievements/achievements.csv) and the
[full JSON catalogue](recomplauncher-achievements.json). The first 50 entries are from the
base game (1,000 G); entries 51–54 are from the 8-Ball Pack (100 G).

The DRIG status column is not part of the original description. It tracks implementation
separately. The 45 implemented events form the [list to publish](recomplauncher-achievements-publish.json) (it supersedes the [three-entry smoke list](recomplauncher-achievements-smoke.json)).
The [full format-1 list](recomplauncher-achievements-format1.json) rounds Xbox gamerscore to the
launcher scale without changing the source catalogue. Format 1 displays a standard star instead
of a custom icon. See the [upload and test guide](RECOMPLAUNCHER_ACHIEVEMENTS.md).

| Xbox | Original title | DRIG event | Xbox G | GameFAQs description | DRIG trigger proposal | DRIG status or dependency | Xbox icon |
|---:|---|---|---:|---|---|---|---|
| [1](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=Spin%20%26%20Win) | Spin & Win | `win-after-full-spin` | 10 | You spun your car 360º and still won the race | Win after spinning a full turn | Implemented. A spin of the original's yaw-rate detector (over 306° within 4.5 s), then a classified win | [PNG](gamefaqs-achievements/icons/01.png) |
| [2](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=Airborne) | Airborne | `airtime-one-second` | 15 | You took to the air for more than 1 second! | Stay off the ground for longer than a second | Implemented. 1.0 s or more with no wheel contact | [PNG](gamefaqs-achievements/icons/02.png) |
| [3](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=Road%20Block) | Road Block | `multi-car-pileup` | 10 | You were in a pile-up with over 3 cars! | Take part in a multi-car pileup | Implemented. Player in a contact group of more than three cars within 2 s | [PNG](gamefaqs-achievements/icons/03.png) |
| [4](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=Car%20Wreck) | Car Wreck | `severe-car-damage` | 5 | You have caused insane damage to your car | Cause severe damage to the player car | Implemented. Terminal damage this race with lattice deformation above 0.25 | [PNG](gamefaqs-achievements/icons/04.png) |
| [5](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=Combo%20King) | Combo King | `drift-chain-50` | 20 | You achieved a x50 drift multiplier | Reach a 50× drift chain | Implemented. Drift combo reaches 50 | [PNG](gamefaqs-achievements/icons/05.png) |
| [6](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=Gotta%20Drive%20%27Em%20All) | Gotta Drive 'Em All | `drive-base-roster` | 30 | You’ve driven every car in the game! | Drive the full original car roster | Implemented. Saved distance above 0 in each of the 45 cars the database counts | [PNG](gamefaqs-achievements/icons/06.png) |
| [7](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=Driver%20for%20Hire) | Driver for Hire | `race-for-teams-in-every-region` | 10 | You have raced for a team from every region! | Drive for a team in every region | Implemented. Driver offers driven in all three regions | [PNG](gamefaqs-achievements/icons/07.png) |
| [8](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=When%20Will%20I%20Be%20Famous%3F) | When Will I Be Famous? | `enter-hall-of-fame` | 20 | You have got onto the Hall of Fame Leaderboard | Enter a Hall of Fame ranking | Implemented. A place among the first five of any Hall of Fame | [PNG](gamefaqs-achievements/icons/08.png) |
| [9](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=Global%20License) | Global License | `unlock-global-license` | 20 | You have just unlocked your Global License | Unlock the license above the regional tiers | Implemented. The fourth licence | [PNG](gamefaqs-achievements/icons/09.png) |
| [10](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=New%20Kid%20on%20the%20Block) | New Kid on the Block | `first-classified-finish` | 5 | You've completed your first race | Finish a first race | Implemented for ordinary circuit races | [PNG](gamefaqs-achievements/icons/10.png) |
| [11](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=First%20Wheels) | First Wheels | `first-career-car-purchase` | 5 | You have bought your first car! | Purchase a first vehicle | Implemented. The first car bought for the team | [PNG](gamefaqs-achievements/icons/11.png) |
| [12](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=Full%20Rep) | Full Rep | `max-race-reputation` | 10 | You have earned the full reputation available on EXTREME difficulty | Maximize reputation in a race | Implemented. Every option that raises the reputation, Extreme or above, and a won event | [PNG](gamefaqs-achievements/icons/12.png) |
| [13](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=Corporate%20Power) | Corporate Power | `fill-sponsor-slots` | 10 | You filled all livery slots with sponsors! | Fill the sponsorship slots | Implemented. The major and the seven minor places filled | [PNG](gamefaqs-achievements/icons/13.png) |
| [14](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=Stick%20Shift) | Stick Shift | `win-with-manual-gears` | 10 | You won a race using manual gears! | Win with manual shifting | Implemented. Manual gears for the whole race, then a win | [PNG](gamefaqs-achievements/icons/14.png) |
| [15](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=Gentleman%20Driver) | Gentleman Driver | `win-event-without-rival-contact` | 30 | You won an entire Event having made no contact with other cars | Win a whole event without touching rivals | Implemented. No rival contact in any round of a won event; Race Day counts as one round | [PNG](gamefaqs-achievements/icons/15.png) |
| [16](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=Hard%20Charger) | Hard Charger | `win-from-last-in-twelve-car-grid` | 20 | You won a race starting from the back of the pack! | Win a twelve-car race from the last grid slot | Implemented. Last slot of a grid of more than 11 cars, then a win | [PNG](gamefaqs-achievements/icons/16.png) |
| [17](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=High%20Mileage) | High Mileage | `drive-750-miles-in-one-car` | 30 | You've driven 1200km/750 miles in a single car | Cover 750 mi in one vehicle | Implemented. Saved per-car odometer | [PNG](gamefaqs-achievements/icons/17.png) |
| [18](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=Short%20Haul) | Short Haul | `drive-500-miles-total` | 30 | You’ve driven 800km/500 miles | Cover 500 mi across vehicles | Implemented. Saved total odometer | [PNG](gamefaqs-achievements/icons/18.png) |
| [19](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=Long%20Haul) | Long Haul | `drive-1000-miles-total` | 40 | You’ve driven 1,600km/1,000 miles | Reach 1,000 mi total | Implemented. Saved total odometer | [PNG](gamefaqs-achievements/icons/19.png) |
| [20](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=Head%202%20Head) | Head 2 Head | `first-career-head-to-head-win` | 30 | You won your first Head 2 Head! | Win the first head-to-head contest | Implemented. A won head-to-head event | [PNG](gamefaqs-achievements/icons/20.png) |
| [21](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=Hire%20%26%20Fire) | Hire & Fire | `hire-higher-ranked-teammate` | 10 | You've replaced your teammate with a higher ranked driver | Upgrade to a better-ranked teammate | Implemented. The rank of the new team mate is above that of the old one | [PNG](gamefaqs-achievements/icons/21.png) |
| [22](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=Flashback%20%26%20Win) | Flashback & Win | `flashback-circuit-win` | 5 | You have used the Flashback feature and won the race | Recover with Flashback and go on to win | Implemented for ordinary circuit races | [PNG](gamefaqs-achievements/icons/22.png) |
| [23](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=Keep%20Rolling) | Keep Rolling | `roll-over-20-times` | 10 | You have rolled your car a total of 20 times | Accumulate twenty rollovers | Implemented. Saved count of rolls (rounded half rolls per episode), more than 20 | [PNG](gamefaqs-achievements/icons/23.png) |
| [24](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=Sunday%20Drivers) | Sunday Drivers | `win-a-lap-clear` | 30 | You lapped the entire field | Finish a full lap ahead of the field | Implemented. Finish (win or not) with every other car a lap or more down, more than 11 cars, more than one lap | [PNG](gamefaqs-achievements/icons/24.png) |
| [25](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=You%20Again%3F) | You Again? | `lap-a-rival` | 20 | You lapped an opposing car! | Put a competitor a lap down | Implemented. Lead a running rival by a lap in a career round of more than 11 cars and more than one lap | [PNG](gamefaqs-achievements/icons/25.png) |
| [26](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=Last%20Man%20Standing) | Last Man Standing | `win-demolition-derby` | 20 | You managed to be the sole survivor in a Demolition Derby | Outlast all rivals in the derby | Implemented. Every rival out, the player still running | [PNG](gamefaqs-achievements/icons/26.png) |
| [27](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=Le%20Mans%20Rookie) | Le Mans Rookie | `finish-le-mans-endurance` | 15 | You have completed your first Le Mans 24 hour race | Finish a Le Mans 24-hour event | Implemented. Classified at the end of the time-limited Le Mans race | [PNG](gamefaqs-achievements/icons/27.png) |
| [28](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=Keep%20Drifting) | Keep Drifting | `drift-five-seconds` | 10 | You executed a 5 second drift | Keep a drift going for five seconds | Implemented. One drift lasts 5 s | [PNG](gamefaqs-achievements/icons/28.png) |
| [29](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=Filthy%20Rich) | Filthy Rich | `afford-murcielago-gtr` | 25 | You earned enough money to buy the Lamborghini Murcielago GTR | Afford the Murciélago GTR | Implemented. A balance above 1,400,000 | [PNG](gamefaqs-achievements/icons/29.png) |
| [30](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=Power%20Seller) | Power Seller | `sell-car-for-profit` | 25 | You sold a car for more money than you paid for it | Make a profit on a vehicle sale | Implemented. The save keeps what each car cost; a car the team was given does not count | [PNG](gamefaqs-achievements/icons/30.png) |
| [31](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=Globe%20Hopper) | Globe Hopper | `race-at-every-venue` | 30 | You have raced at every location in the game | Race at all venues | Implemented. The 15 venues the database counts | [PNG](gamefaqs-achievements/icons/31.png) |
| [32](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=Top%20of%20the%20Tree) | Top of the Tree | `lead-career-driver-standings` | 35 | Congratulations! You climbed to the top of the Driver Leaderboard | Lead the individual career rankings | Implemented. First place while the own team exists | [PNG](gamefaqs-achievements/icons/32.png) |
| [33](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=Top%20of%20Team%20Leaderboard) | Top of Team Leaderboard | `lead-career-team-standings` | 35 | You climbed to the top of the Team Leaderboard | Lead the team rankings | Implemented. First place while the own team exists | [PNG](gamefaqs-achievements/icons/33.png) |
| [34](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=Record%20Breaker) | Record Breaker | `okatama-full-under-90-seconds` | 10 | You completed a lap of Okatama Grand Circuit in under 90 seconds | Go below 1:30 on the full Okatama layout | Implemented. Layout 33, a lap under 90 s in any car | [PNG](gamefaqs-achievements/icons/34.png) |
| [35](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=Seasoned%20Pro) | Seasoned Pro | `win-all-career-event-trophies` | 30 | You've won all the Event Trophies | Win the complete set of event trophies | Implemented. The 51 events with a trophy won | [PNG](gamefaqs-achievements/icons/35.png) |
| [36](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=City%20Slicker) | City Slicker | `race-at-every-city-venue` | 20 | You’ve raced in every city! | Race at each city venue | Implemented. The 7 venues the database marks as cities | [PNG](gamefaqs-achievements/icons/36.png) |
| [37](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=1st%20and%202nd%20at%20Global) | 1st and 2nd at Global | `finish-team-one-two-at-global-tier` | 25 | Congratulations! Your team was placed 2nd and 1st! | Put both teammates in the top two at the global tier | Implemented. Player and team mate on the first two places, in either order | [PNG](gamefaqs-achievements/icons/37.png) |
| [38](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=Hot%20Lap) | Hot Lap | `beat-authored-lap-benchmark` | 20 | You broke the original lap record! | Beat the benchmark lap | Implemented. The record that the race display calls the world record | [PNG](gamefaqs-achievements/icons/38.png) |
| [39](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=Speed%20Demon) | Speed Demon | `career-reach-200-mph` | 10 | You topped 200mph | Reach 200 mph in a career race | Implemented. Over 200 mph in any player race | [PNG](gamefaqs-achievements/icons/39.png) |
| [40](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=Touge%20King) | Touge King | `win-touge-on-highest-difficulty` | 20 | You won a Touge Event on EXTREME | Win Touge on the highest difficulty | Implemented. Extreme or above | [PNG](gamefaqs-achievements/icons/40.png) |
| [41](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=Back%20To%20Front) | Back To Front | `win-crossing-line-in-reverse` | 10 | You crossed the finish line in reverse | Take the finish in reverse while leading | Implemented. Reverse gear or moving backwards across the line, then a win | [PNG](gamefaqs-achievements/icons/41.png) |
| [42](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=Winning%20Streak) | Winning Streak | `win-every-event-round` | 15 | You have won all races in an Event! | Win all rounds of a multi-race event | Implemented. Every round of a career event of two or more rounds won | [PNG](gamefaqs-achievements/icons/42.png) |
| [43](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=Le%20Mans%20Legend) | Le Mans Legend | `win-le-mans-in-pro-mode` | 30 | You’re a True Pro! You beat the 24hr Le Mans | Win the Le Mans endurance race in Pro Mode | Implemented. A won Le Mans event in Pro Mode | [PNG](gamefaqs-achievements/icons/43.png) |
| [44](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=First%20Win%21) | First Win! | `first-circuit-win` | 10 | You have won a race! | Take a first race victory | Implemented for ordinary circuit races | [PNG](gamefaqs-achievements/icons/44.png) |
| [45](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=Team%20Win) | Team Win | `first-career-team-event-win` | 20 | Your team has won its first Event! | Secure the team's first event victory | Implemented. The team win of the bank page | [PNG](gamefaqs-achievements/icons/45.png) |
| [46](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=Online%20Elite) | Online Elite | `reach-elite-online-rank` | 30 | You have reached the 'Elite' rank in the Xbox LIVE game mode. | Reach Elite in ranked online racing | Blocked on multiplayer. Requires a DRIG multiplayer ranking equivalent | [PNG](gamefaqs-achievements/icons/46.png) |
| [47](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=Online%20Legend) | Online Legend | `reach-top-online-rank` | 50 | You have reached the highest rank in the Xbox LIVE game mode. | Reach the top rank online | Blocked on multiplayer. Requires a DRIG multiplayer ranking equivalent | [PNG](gamefaqs-achievements/icons/47.png) |
| [48](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=Beat%20Codies) | Beat Codies | `beat-marked-online-opponent` | 30 | You beat the developer or someone who has beaten the developer online | Defeat a developer or a player who inherited the marker | Blocked on multiplayer. Requires multiplayer and a new lineage design | [PNG](gamefaqs-achievements/icons/48.png) |
| [49](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=First%20Xbox%20LIVE%20Win) | First Xbox LIVE Win | `first-ranked-online-win` | 10 | You won your first ranked Xbox LIVE race | Record a first ranked online win | Blocked on multiplayer. Requires ranked multiplayer | [PNG](gamefaqs-achievements/icons/49.png) |
| [50](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=Five%20Xbox%20LIVE%20Wins) | Five Xbox LIVE Wins | `five-ranked-online-wins` | 30 | You've won 5 Xbox LIVE races! | Log five ranked online wins | Blocked on multiplayer. Requires ranked multiplayer | [PNG](gamefaqs-achievements/icons/50.png) |
| [51](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=Drift%20Master) | Drift Master | `8-ball-drift-chain-99` | 25 | You got a 99x drift combo in an 8 Ball Pack car | Reach a 99× drift chain in an 8 Ball Pack vehicle | Planned, 8 Ball Pack. DLC vehicle IDs and combo counter | [PNG](gamefaqs-achievements/icons/51.png) |
| [52](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=Gas%20Guzzler) | Gas Guzzler | `8-ball-drive-over-250-miles-in-one-car` | 25 | You clocked up over 250 miles/400 km in your favourite 8 Ball Pack car | Cover more than 250 mi in one car from that pack | Planned, 8 Ball Pack. DLC vehicle IDs and per-car odometer | [PNG](gamefaqs-achievements/icons/52.png) |
| [53](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=Clean%20Passing) | Clean Passing | `8-ball-clean-win-from-last` | 25 | You won a clean race from the back of the pack in one of the 8 Ball Pack cars | Win from the rear in a pack car while driving cleanly | Planned, 8 Ball Pack. DLC vehicle, starting slot, contacts and result | [PNG](gamefaqs-achievements/icons/53.png) |
| [54](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements#:~:text=Jack%20of%20All%20Trades) | Jack of All Trades | `8-ball-win-online-in-every-car` | 25 | You won an Xbox LIVE race in each of the 8 Ball Pack cars | Win online in every vehicle from the pack | Blocked on multiplayer. Requires multiplayer and the DLC roster | [PNG](gamefaqs-achievements/icons/54.png) |

## Current implementation

Classified circuit results in Race Day and GRID World drive the first three local milestones.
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
reference above.

### Race-side achievements

Twenty more achievements are decided by a race alone, without career state
(`crates/grid-app/src/achievements/race.rs`). Each kind of condition has one shared
mechanism that runs in every player race, on every track, layout, car and discipline:

- Player telemetry each fixed tick: the heading's yaw rate for Spin & Win, wheel contact for
  Airborne, the body's up axis for Keep Rolling, speed for Speed Demon and the odometers,
  terminal damage and lattice deformation for Car Wreck, the drift combo and drift length,
  and the gearbox mode.
- Car-to-car contacts of the field: Road Block and the no-contact record for Gentleman Driver.
- The standings at the player's finish: wins, grid slot, laps covered, reverse crossing,
  derby eliminations and the Le Mans time limit.
- Long-term progress in `achievements/progress.json` beside the unlock files: the total and
  per-car odometers, the roll count, and the rounds of the current career event. The race
  saves it every 30 s of racing, at the finish and when an achievement unlocks.

| Xbox reference | DRIG title | DRIG event ID | Decided |
|---:|---|---|---|
| 1 | Spin & Win | `win-after-full-spin` | at a win after a full spin in the same race |
| 2 | Airborne | `airtime-one-second` | during the race |
| 3 | Road Block | `multi-car-pileup` | during the race |
| 4 | Car Wreck | `severe-car-damage` | during the race |
| 5 | Combo King | `drift-chain-50` | during the race |
| 14 | Stick Shift | `win-with-manual-gears` | at the player's win |
| 15 | Gentleman Driver | `win-event-without-rival-contact` | at a Race Day win, or when a career event is paid |
| 16 | Hard Charger | `win-from-last-in-twelve-car-grid` | at the player's win |
| 17 | High Mileage | `drive-750-miles-in-one-car` | during the race (saved distance) |
| 18 | Short Haul | `drive-500-miles-total` | during the race (saved distance) |
| 19 | Long Haul | `drive-1000-miles-total` | during the race (saved distance) |
| 23 | Keep Rolling | `roll-over-20-times` | during the race (saved count) |
| 24 | Sunday Drivers | `win-a-lap-clear` | at the player's finish |
| 25 | You Again? | `lap-a-rival` | during the race |
| 26 | Last Man Standing | `win-demolition-derby` | when the last rival is out, in a field of at least 8 cars (0x64E130 via 0x5D4200 [V], F1338) |
| 27 | Le Mans Rookie | `finish-le-mans-endurance` | at the end of the Le Mans race |
| 28 | Keep Drifting | `drift-five-seconds` | during the race |
| 39 | Speed Demon | `career-reach-200-mph` | during the race |
| 41 | Back To Front | `win-crossing-line-in-reverse` | at the player's win |
| 42 | Winning Streak | `win-every-event-round` | when a career event of two or more rounds is paid |

Wins count where First Win! counts: classified circuit races in Race Day and GRID World.
Scripted and autopilot races unlock nothing and add no distance, unless
`GRID_ACHIEVEMENTS_CHECK=1` is set; that check unlocks locally only and never reports to
RecompLauncher. As in the original's car monitor (docs/re/ACHIEVEMENTS_RE.md, "The car
monitor"), a Flashback rewinds this race's distance, top speed, airtime, rolls, spins and
contact to the rewind point; unlocks already granted stay. Spin & Win, Flashback & Win, Back
To Front and Hard Charger do not have the original's game-mode and event-type gates yet
(backlog row 388).

The thresholds come from the original game configuration where it has them (500, 1000 and
750 miles, 1.0 s in the air, 20 rolls, 200 mph, a 50x combo, a 5 s drift, a pile-up of more
than 3 cars, lattice deformation above 0.25, more than 11 cars for Hard Charger, You Again?
and Sunday Drivers). Where the original rule was not read, DRIG's rule is an
interpretation; [re/ACHIEVEMENTS_RE.md](re/ACHIEVEMENTS_RE.md) lists the original addresses,
the thresholds and each interpretation.

### Career achievements, laps and collections

Twenty-two more follow the original's rules (docs/re/ACHIEVEMENTS_RE.md, "Career rules"):

- What the saved career proves is looked at whenever GRID World saves
  (`achievements/career.rs`, `standing`), as the original looks at it all the time.
- What an event's end earns is decided once, when the event is paid (`Ended`). A driver offer is
  an event here too.
- Buying, selling and hiring report themselves. The career save keeps what each car cost.
- Laps are judged by the race display's best lap: Hot Lap comes with its "World record".
- The cars driven and the venues raced at are kept in `achievements/progress.json` and count in
  every mode.

| Xbox reference | DRIG title | DRIG event ID | Decided |
|---:|---|---|---|
| 6 | Gotta Drive 'Em All | `drive-base-roster` | after a race |
| 7 | Driver for Hire | `race-for-teams-in-every-region` | when the career is saved |
| 8 | When Will I Be Famous? | `enter-hall-of-fame` | when the career is saved |
| 9 | Global License | `unlock-global-license` | when the career is saved |
| 11 | First Wheels | `first-career-car-purchase` | at the purchase |
| 12 | Full Rep | `max-race-reputation` | when an event is paid |
| 13 | Corporate Power | `fill-sponsor-slots` | when the career is saved |
| 20 | Head 2 Head | `first-career-head-to-head-win` | when the career is saved |
| 21 | Hire & Fire | `hire-higher-ranked-teammate` | at the hiring |
| 29 | Filthy Rich | `afford-murcielago-gtr` | when the career is saved |
| 30 | Power Seller | `sell-car-for-profit` | at the sale |
| 31 | Globe Hopper | `race-at-every-venue` | after a race |
| 32 | Top of the Tree | `lead-career-driver-standings` | when the career is saved |
| 33 | Top of Team Leaderboard | `lead-career-team-standings` | when the career is saved |
| 34 | Record Breaker | `okatama-full-under-90-seconds` | during the race |
| 35 | Seasoned Pro | `win-all-career-event-trophies` | when the career is saved |
| 36 | City Slicker | `race-at-every-city-venue` | after a race |
| 37 | 1st and 2nd at Global | `finish-team-one-two-at-global-tier` | when an event is paid |
| 38 | Hot Lap | `beat-authored-lap-benchmark` | during the race |
| 40 | Touge King | `win-touge-on-highest-difficulty` | at a Race Day win, or when a career event is paid |
| 43 | Le Mans Legend | `win-le-mans-in-pro-mode` | when an event is paid |
| 45 | Team Win | `first-career-team-event-win` | when an event is paid |

GRID World names a new unlock on the page after the event, or in the message of the sale,
purchase or hiring that earned it.

**An older career.** When GRID World opens a career, it credits what the save proves: the licences,
places, wins, sponsors, balance and driver offers, a bought car, and the venues of the layouts raced.
Laps kept from older races prove their venue as well. These count as earned earlier and reach
RecompLauncher as Casual in the next session. What a save does not tell counts from now on: Power
Seller, Hire & Fire, Full Rep, Touge King, Le Mans Legend, Team Win, 1st and 2nd at Global, Hot Lap
and Record Breaker. A career that a script or the autopilot plays unlocks nothing.

The other rows need multiplayer (46-50, 54) or the 8 Ball Pack cars (51-53).

### The list for the page

`achievements::list::overview(data_dir)` gives the achievements page (row 222) all 54 entries in
the catalogue's order, from files alone, so it works without an open career. The event name is
the only key: the catalogue and RecompLauncher number the achievements differently.

- Title and description come from [recomplauncher-achievements.json](recomplauncher-achievements.json), built into the program.
- The date is the time an unlock writes into its file. Files from before that are empty: their own
  time is given instead and marked as not exact.
- Progress is given only where something is counted: Short Haul, Long Haul, High Mileage (the car
  driven farthest), Keep Rolling, whose rule is "more than 20 rolls", so its target is 21, the cars,
  venues and cities driven, and from the career's last save the regions, sponsors, trophies and money.
- `Available` says why one cannot be earned: it needs online play, needs extra content, or has no
  trigger yet.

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
or keep a run-level total (done for the race-side measures, which the original rewinds).

### 3. Add persistence and a player-facing collection

Keep the existing three IDs stable so a later build can import the current unlock files.
Persist unlocks and progress under the active player data directory with a versioned format,
safe updates and duplicate protection. Add a collection screen with descriptions, locked
and earned states, progress for counters, and separate base-game and add-on groups. Check
that a brand-new player, a player with existing unlocks and a player with an older career
can all open the screen. Define and test the policy for retroactive credit before offering it.
Stats and Results show only new unlocks, above the heading. The notice fits up to three
names per page and cycles every three seconds for longer lists. Replay hides it with the
panel and pauses the page clock. The notice updates independently of table selection.

### 4. Integrate with RecompLauncher

Use the [Recomp Achievements event format](https://github.com/elripalda/RecompAchievements/blob/main/docs/SPEC.md).
The 45 implemented events are mapped in the [RecompLauncher publish list](recomplauncher-achievements-publish.json); a test keeps it equal to the events the code emits.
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
