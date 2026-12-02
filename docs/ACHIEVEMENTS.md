# DRIG achievements and the Xbox 360 reference

The Xbox 360 release has 50 base achievements (1,000 G) and four more in the 8 Ball Pack
(100 G). The [complete GameFAQs list](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements)
and [TrueAchievements list](https://www.trueachievements.com/game/grid-xbox-360/achievements)
provide the original titles and conditions. Numbers below follow GameFAQs, which makes it
possible to compare each item with the reference without using its title or artwork in DRIG.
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

The initial implementation uses ordinary circuit events with opponents in Race Day or
GRID World. It persists three DRIG IDs under the active data directory, writes a log line
on the first unlock, and shows newly earned titles at the end of the race. An actual
classified finish is required, and scripted or autopilot sessions are excluded.
The Flashback milestone also requires a victory and a rewind that spent a charge.
There is no dedicated collection screen or RecompLauncher event forwarding yet. Future gameplay messages and artwork belong to DRIG. The Xbox Live
items need multiplayer equivalents and should stay out of an offline completion requirement.
