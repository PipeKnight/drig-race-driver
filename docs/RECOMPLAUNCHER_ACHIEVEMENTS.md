# DRIG achievements in RecompLauncher

Use the RecompStore developer hub to publish the achievement list on DRIG's RecompLauncher page.

DRIG saves achievements in the player's data directory and shows new unlocks on the race results screen. When launched from RecompLauncher, DRIG also sends the events over the `RL_SESSION` channel. The transport is a named pipe on Windows, a Unix socket on macOS and Linux, and a loopback TCP connection authenticated with the key in the launch intent on Android.

## Reference catalogue

The [complete JSON catalogue](recomplauncher-achievements.json) contains 54 entries in GameFAQs
order, including the original titles, descriptions, and Xbox gamerscore. The [CSV](gamefaqs-achievements/achievements.csv)
maps all 54 entries to the original PNGs preserved in this repository. Format 1 uses a standard
star instead of the PNGs.

The [full format-1 JSON](recomplauncher-achievements-format1.json) keeps the 54 IDs, event names,
titles and descriptions, but rounds the Xbox score to the closest of **5, 10, 25, or 50**.
The changes are 15 → 10, 20 → 25, 30 → 25, 35 → 25 and 40 → 50; no score in this
catalogue is exactly between two allowed values. The Xbox reference is unchanged.

**Publish the [45-entry list](recomplauncher-achievements-publish.json)** (owner decision,
8 December 2026). It holds exactly the 45 events DRIG emits, which are the entries with
`"implemented": true` in the reference catalogue. Each is copied unchanged from the full
format-1 list (830 points in all). The other 9 cannot unlock yet, so the full list stays
unpublished. The earlier [three-entry smoke list](recomplauncher-achievements-smoke.json) is
superseded. Its three entries are the first three of the new list, with the same IDs.

A test keeps the files in step:
`achievements::launcher::tests::hub_list_maps_the_local_achievements_to_numeric_ids`
(`cargo test --release -p grid-app --bin grid-app -- achievements::launcher`). It fails when the publish
list, the `implemented` flags and the events the code emits differ, and when a publish row
differs from its full format-1 row. When a new trigger lands, copy its row from the full list
into the publish list and set its flag in the same commit.

## Upload the list

RecompLauncher's achievement service is currently in alpha. The owner publishes the list; agents do not upload it.

1. Sign in to the [RecompStore developer hub](https://recompstore.com/hub) and open `drig-race-driver`.
2. Under **PC recomps → Achievements**, replace the draft list with the contents of
   [`docs/recomplauncher-achievements-publish.json`](recomplauncher-achievements-publish.json) and save it as a draft.
   If the section is unavailable, use the [RecompLauncher submission form](https://recomplauncher.com/submit) or the project's Discord.
3. Test the draft with a DRIG build that contains these triggers (main from commit `d12c471b`, log F1207).
   "Test in game" below describes the cases.
4. Set `versions` to the version of the first public DRIG release that contains these triggers, then submit the list for review.
   The file in the repository omits `versions` until that release exists, so it can be tested with local builds.
5. After publication, confirm that all 45 entries appear in the **Achievements** tab for DRIG.

**IDs and events stay fixed once the list is published.** RecompLauncher stores unlocks by the
numeric `id`, and DRIG sends the string in `event`. After publication, never renumber an entry,
reuse an ID or rename an event. A later list may only add entries. These are the full
catalogue's IDs 1–45; the remaining 9 entries will keep theirs, 46–54.

Titles and point values follow the [Xbox 360 reference](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements),
with each score rounded to the launcher scale. The owner owns the titles, descriptions, points
and icons. The project owner recorded permission to use the Xbox achievement names,
descriptions and icons. Format 1 uses the same star for every achievement.
- The [full 54-entry reference](ACHIEVEMENTS.md#xbox-360-reference-and-drig-events) also records
  the planned events and links the archived original icons.
- The [RecompAchievements specification](https://github.com/elripalda/RecompAchievements/blob/main/docs/SPEC.md)
  defines the upload format and channel.
- [ACHIEVEMENTS.md](ACHIEVEMENTS.md#race-side-achievements) describes the DRIG rules.
- [re/ACHIEVEMENTS_RE.md](re/ACHIEVEMENTS_RE.md) gives the original evidence and marks the interpretations.

| ID | Title | Event | DRIG unlock condition | Points |
|---:|---|---|---|---:|
| 1 | New Kid on the Block | `first-classified-finish` | Finish a circuit race against opponents with a classified result | 5 |
| 2 | First Win! | `first-circuit-win` | Win a circuit race against opponents | 10 |
| 3 | Flashback & Win | `flashback-circuit-win` | Win a circuit race against opponents after using Flashback | 5 |
| 4 | Spin & Win | `win-after-full-spin` | Win a circuit race after a full 360° spin in it | 10 |
| 5 | Airborne | `airtime-one-second` | No wheel or body contact for more than 1 s | 10 |
| 6 | Road Block | `multi-car-pileup` | The player in a connected group of more than 3 cars in contact within 2 s | 10 |
| 7 | Car Wreck | `severe-car-damage` | Damage of the player car reaches 25 % | 5 |
| 8 | Combo King | `drift-chain-50` | A drift combo multiplier of 50x | 25 |
| 9 | Gotta Drive 'Em All | `drive-base-roster` | Drive each of the 45 cars of the game at least once, in any mode (saved) | 25 |
| 10 | Driver for Hire | `race-for-teams-in-every-region` | Drive a driver offer in each region: Europe, the United States and Japan | 10 |
| 11 | When Will I Be Famous? | `enter-hall-of-fame` | Be among the first five in an event's Hall of Fame | 25 |
| 12 | Global License | `unlock-global-license` | Reach the Global licence | 25 |
| 13 | First Wheels | `first-career-car-purchase` | Buy a car, new or used | 5 |
| 14 | Full Rep | `max-race-reputation` | Win a career event on Extreme or Ninja in Pro Mode, locked to the head camera, with manual gears, realistic damage and no driver aids | 10 |
| 15 | Corporate Power | `fill-sponsor-slots` | Have a sponsor in all eight places | 10 |
| 16 | Stick Shift | `win-with-manual-gears` | Win a circuit race on the manual gearbox for the whole race | 10 |
| 17 | Gentleman Driver | `win-event-without-rival-contact` | Win a Race Day race, or a whole career event, without touching a rival car | 25 |
| 18 | Hard Charger | `win-from-last-in-twelve-car-grid` | Win a circuit race from the last slot of a grid of 12 or more cars | 25 |
| 19 | High Mileage | `drive-750-miles-in-one-car` | 750 miles in one car, over all races (saved) | 25 |
| 20 | Short Haul | `drive-500-miles-total` | 500 miles over all races (saved) | 25 |
| 21 | Long Haul | `drive-1000-miles-total` | 1000 miles over all races (saved) | 50 |
| 22 | Head 2 Head | `first-career-head-to-head-win` | Win a head-to-head event | 25 |
| 23 | Hire & Fire | `hire-higher-ranked-teammate` | Hire a team mate of a higher licence rank than the one they replace | 10 |
| 24 | Keep Rolling | `roll-over-20-times` | Roll the car over 20 times, over all races (saved) | 10 |
| 25 | Sunday Drivers | `win-a-lap-clear` | Win a circuit race with every rival still running at least one lap behind | 25 |
| 26 | You Again? | `lap-a-rival` | Lap a rival that is still racing (not in the derby) | 25 |
| 27 | Last Man Standing | `win-demolition-derby` | Be the last car running in a Demolition Derby | 25 |
| 28 | Le Mans Rookie | `finish-le-mans-endurance` | Be running or classified when the time-limited Le Mans race ends | 10 |
| 29 | Keep Drifting | `drift-five-seconds` | Hold one drift for 5 s | 10 |
| 30 | Filthy Rich | `afford-murcielago-gtr` | Have more than 1,400,000 in the bank | 25 |
| 31 | Power Seller | `sell-car-for-profit` | Sell a car, to the dealer or on eBay, for more than it cost | 25 |
| 32 | Globe Hopper | `race-at-every-venue` | Race at all 15 venues that count, in any mode (saved) | 25 |
| 33 | Top of the Tree | `lead-career-driver-standings` | Lead the Driver Rankings with your own team | 25 |
| 34 | Top of Team Leaderboard | `lead-career-team-standings` | Lead the Team Rankings | 25 |
| 35 | Record Breaker | `okatama-full-under-90-seconds` | Drive a lap of the Okutama Grand Circuit in under 90 s | 10 |
| 36 | Seasoned Pro | `win-all-career-event-trophies` | Win all 51 events of the three regions and the Global tier, head-to-heads and Le Mans aside | 25 |
| 37 | City Slicker | `race-at-every-city-venue` | Race at all 7 city venues, in any mode (saved) | 25 |
| 38 | 1st and 2nd at Global | `finish-team-one-two-at-global-tier` | Finish an event of the Global tier with your team first and second | 25 |
| 39 | Hot Lap | `beat-authored-lap-benchmark` | Beat the original's record for the layout and the car's grade | 25 |
| 40 | Speed Demon | `career-reach-200-mph` | Reach 200 mph | 10 |
| 41 | Touge King | `win-touge-on-highest-difficulty` | Win a touge event on Extreme or Ninja, in Race Day or GRID World | 25 |
| 42 | Back To Front | `win-crossing-line-in-reverse` | Win a circuit race crossing the line in reverse gear or backwards | 10 |
| 43 | Winning Streak | `win-every-event-round` | Win every round of a career event of two or more rounds | 10 |
| 44 | Le Mans Legend | `win-le-mans-in-pro-mode` | Win a Le Mans race of GRID World in Pro Mode | 25 |
| 45 | Team Win | `first-career-team-event-win` | Finish a career event with your team on the most points | 25 |

## Test in game

- Use a separate player profile. Launch DRIG from RecompLauncher and finish a regular Race Day circuit race against opponents. For the first three entries, finish the first race below first place, win the next race without using Flashback, then win after using Flashback. Check each unlock against the table.
- Launch DRIG directly with the same data directory and check that local achievements still work. When that directory is used in the next launcher session, existing unlocks are imported as **Casual**. A new qualifying finish in a live session can promote an unlock to **Ranked** under the launcher's rules.
- To test a dropped connection, stop the test channel, finish a qualifying race, then reopen the channel at the same endpoint. DRIG saves the unlock locally and retries queued events when the connection resumes in the same process. If the game exits first, the saved unlock is imported in the next session.
- Use `GRID_ACHIEVEMENTS_CHECK=1` for local diagnostics. Races run with this switch award local achievements and send no live unlocks to RecompLauncher.
- The new entries unlock in Race Day and GRID World races driven by the player. A Flashback
  does not undo a contact, a spin or distance already driven. Most cases take one or two races:
  - Road Block: start from the back of a full grid and drive into the first-corner pack.
  - Car Wreck: hit walls until the damage reaches 25 %.
  - Airborne and Keep Rolling: use a jump or kerb hard enough to leave the ground. Rolls add up across races.
  - Combo King and Keep Drifting: a Drift event.
  - Spin & Win, Stick Shift, Hard Charger, Sunday Drivers, You Again? and Back To Front: a Race Day circuit race with an easy field.
    Spin a full turn, use the manual gearbox, start last of 12 or more, lap the field, or cross the line in reverse, as each entry asks.
  - Gentleman Driver: win a Race Day race without touching a rival. In GRID World, it is decided when a whole event pays out.
  - Winning Streak: in GRID World, win every round of an event with two or more rounds.
  - Last Man Standing and Le Mans Rookie: the Demolition Derby and Le Mans events.
  - First Wheels, Power Seller and Hire & Fire: buy a car, sell one for more than it cost, and replace the
    team mate with one of a higher rank. The page's message names the unlock.
  - Full Rep, Touge King, Le Mans Legend, Team Win and 1st and 2nd at Global: at the end of the event, on the rewards' last page.
  - Hot Lap and Record Breaker: when the lap is completed.
  - The other career entries: as soon as the career reaches the state, also when an older career is opened (then as Casual in the next session).
  - Speed Demon and the distance entries: long straights and many races. Distance is saved in `achievements/progress.json` and carries over between sessions.
- An unlock is sent when it happens, during the race or at the finish, not only on the results screen.
- On Android, use a RecompLauncher build with achievements support and start DRIG from a closed state so it receives the channel in its launch intent. Test both a fresh launch and relaunching after closing the game.
