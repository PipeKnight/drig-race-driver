# Career screen (career entry)

18 October 2026, Claude Code (F424). Code: `crates/grid-app/src/career_screen.rs`. Launcher: `launchers/Play GRID Career.cmd` (`grid-app --career`).

A minimal career front end. It runs one own-team career event at a time with the existing race code and pays it with `grid_tools::career` (F416, [CAREER_RESEARCH.md](CAREER_RESEARCH.md)). It uses the same desktop window host as the [event menu](EVENT_MENU.md).

Labels: **[D]** read from shipped data; **[V]** verified in the original's code (via CAREER_RESEARCH.md); **AUTHORED** a choice of this port.

## Pages (F771, backlog row 60)

Since F771 the screen follows the original's GRID World page tree (`states.xml`/`flow.xml`), as text lists in the port's own layout (the original's look, 3D backdrop and transitions beyond the fade are not ported). Titles and button help lines are the original's language strings where they exist (`career_menu_*`, `team_management_*`, `driver_offers_screen_title`, `vehicle_select_title`, `buy_new_button_header`, `buy_on_ebay_button_header`, `cpodium_region_header_*`, …), with an English fallback.

| Page | Original screen | Rows | Back goes to |
|---|---|---|---|
| GRID World | `career_menu` | Race Events (n open), Driver Offers (n), My Team, View Cars (n), Event in progress, Main Menu; the status lines below | quit (`career_quit`) |
| Race Events | `career_podium_choose_region` | Europe, USA, Japan, International, Le Mans, each with its open count | GRID World |
| a pack of the extra content | none (AUTHORED) | its championships, with races and first prize; the line stands under the regions while the extra content is on ([DLC_PACKS.md](DLC_PACKS.md) section 4.2) | Race Events |
| a region | `podium_choose_event_*` | its open events, sorted by tier `order_index`, then event `order_index`: "tier: event (n races, first $)" | Race Events |
| event details | `career_podium_event_details` (Race Info tab) | Select Car; the info shows region, tier, prize for first, reputation pot, each race (route, laps) and the cars | the region |
| Select Car | `event_vehicle_select`, `buy_vehicle_buttons` | each event car the team owns (starts the event with it), Buy New for each purchasable car it does not own, Buy On eBay | event details |
| Driver Offers | `driver_offers_select` | the offers the port can run, with their car; the original's glyph `driver_offers` with its boards (`garage_menu_pages.rs`, F1974) | GRID World; the main menu until the team exists |
| offer details | `driver_offers_details` | Enter accepts the offer. The camera goes to the chosen board; below it stands a pane with the tabs Event (series, track, length, route) and Car (the maker as heading, the model under it, six ratings), changed with Left and Right (F1996) | Driver Offers |
| My Team | `team_management` | Team Mate, Sponsors, Change Name, Branding, Team Rankings, Driver Rankings (own team only) | GRID World |
| Team Mate, Sponsors | team mate search, sponsor designer | as before (F466); Sponsors: eight slots, a slot's Replace / Remove / Swap (F808) | My Team |
| View Cars | `view_vehicles` | the team's cars; Buy On eBay | GRID World |
| a car | car options (`sell_vehicle_button_header`, `sell_on_ebay_button_header`) | Test Drive, Sell Car (asks first), Sell on eBay, Wash Car; a listed car: Test Drive, Wash Car. The last car cannot be sold | View Cars |
| Sell on eBay | `sell_vehicle_ebay` | length (1 to 4 events), start price, Buy It Now; Left/Right step them, a held key faster; Sell on eBay | the car |
| Buy On eBay | eBay Motors | used cars of the open events' models the team does not own (from Select Car: that event's models only) | Select Car or View Cars |
| the event | (in-event state) | each race and its place, the standings so far, Next race / Abandon event | — (Escape: GRID World) |
| rewards | the post-event screens (below) | Continue | — (Escape: Continue) |
| Team name | `keyboard_title_enter` / `edit_team_name_pc_*` (PC keyboard entry) | OK with the typed name | My Team (none while the team is unnamed) |
| Team Branding | `livery_designer` | In the garage: Pattern, Colours, Number, each with its ring of pills, Undo, Randomise, Toggle Free View; Back keeps the livery. As text: Pattern, Primary, Secondary and Tertiary Colour, Number (Left/Right step, Select cycles), Randomise, Confirm | My Team |
| Le Mans | `lemans_select` | Driver Offers (n), Team Entry (n open), Skip Le Mans, GRID World | — |
| Skip Le Mans? | `confirm_reject_lemans` | Yes (refuse), No | Le Mans |
| End Of Season | `season_end_info` | Continue (Driver Rankings) | — |
| Driver Rankings, Team Rankings | `eos_driver_leaderboard`, `eos_team_leaderboard` (from My Team: its leaderboard buttons) | Continue (after End Of Season: Team Rankings, then the season ends), Find me / Find my team mate / Find my team, Hire driver; the text page also Previous, Next | My Team (after End Of Season: none, from the teams the drivers) |
| Start Of Season | `season_start_info` | Continue | — |

Car ownership is enforced as in the original: an event starts only with a car of its `event_vehicle` list that the team owns (`event_vehicle_select` lists the team's cars [D]); before F771 the port started an event with its first raceable car whether owned or not. Founding the team still gives the free car (F466).

### Rewards after an event or a driver offer

The original shows the post-event results as a series of screens (`states.xml` `f_e_*`; order [V], recorded, CAREER_RESEARCH.md §16). The port shows them as pages in that order and skips an empty one:
1. **Event Standings - Drivers** (`driver_event_standings_*`): the event points table (own-team events with points).
2. **Event Standings - Teams** (`team_event_standings_*`).
3. **Hall of Fame** (`hall_of_fame_*`): only when the win moved the player in it.
4. **Sponsor Objectives** (`sponsor_objectives_update_title`): the last race's verdict and pay for the player, then a page for the team mate when he raced.
5. **Driver Offer Update** (`do_update_screen_title`), after a driver offer instead of 1 to 4: objective, wages and reward.
6. **Reputation Earned** (`eos_rep_earned_header`): only when points were earned. On the desktop the
   loading screen shows it with the original's panel (FRONT_END_FLOW.md "The reputation page after an
   event"); the text page is left for driver offers and Android.
7. **Bank Account** (`bank_rewards_screen_title`): the bank rows, total, Balance, Season's Earnings.
8. **New Sponsor Offers** (`rewards_sponsors_title`): name, objective and money of each.
9. **Team News** (AUTHORED): the founded team, unlocked cars and the eBay sales and bids. The original has garage scenes and popups for them.

Where the loading screen after the race shows 1 to 4 with their own artwork (FRONT_END_FLOW.md "Loading standings extras"), the rewards start with 6 (`skip_reward_standings`).

The standings and sponsor lines are computed before the event is paid (`apply_event_in_classes` moves the money). Continue (or Escape) goes to the next page, and after the last one to GRID World, or to Driver Offers until the team exists.

## What the screen shows

- Status (GRID World page; the money, the team and a licence stand on the bar over every page, `career_screen/status_bar.rs`, F1961): money, total reputation and overall rank, the five regional reputations with each region's rank (`Career::rank`), licences out of 7 (`Career::licences`) and the season (`season_number`, `season_state`, counted entries).
  - Its glyphs [D `fePersistentDatabase.pssg`]: `overlay_info_player`, `overlay_info_rep`, before the team `overlay_info_cash_required`. Letters `swiss_black0`, 23 high; a longer text is squeezed into its box (`clampwidth`: 200 units for money and missing cash, 111.6 for reputation), so the plate never grows beyond 209.
  - `overlay_pill_highlight`, white with an opacity of 0.13, lies over the upper half of plate and letters: both have two shades (F2027).
- Open events: `Career::event_open` events that the port can run:
  - every competition format the port has a discipline for (row 182, F1370): single race (1, including head-to-heads, F478, and Le Mans selection events, F507, but not a Le Mans selection head-to-head), demolition (2), drift battle (3), Drift GP (4), drift freestyle (5), pro touge (6) and midnight touge (7). The route must suit the format by the event menu's rule (`event_menu::supported`); see "Career profiles by format" below;
  - at least one `event_vehicle` model the discipline runs (`event_menu::runs_car`: the stock car `stk` in a demolition, else `series::RACEABLE`) whose `cars/<stem>` folder exists. The first one is the player's car, and every one is used for the field;
  - `num_competitions` usable layouts in the event's `event_track_pool`: lap races (no time limit, except the time-limited Le Mans 24 Hours, F507, and the drift freestyle, which runs on its time limit only) on a layout the format runs (`event_menu::supported`), with the route folder present.
- During an event: its races, each finished place, the event standings so far, and the next race (layout, laps, grid slot), or Abandon event.
- After the last race: the payout lines (Championship position, Prize Money, Teammate Prize Money, Team Win Bonus, Sponsorship Money, total, Balance, Season's Earnings, reputation with its base and bonus, new sponsor offers).
- Text is plain English (AUTHORED). An event's name is `db_<name>` from the language file when that string exists, else the database name.
- Controls: Up/Down, Select, Back/Escape (the page's parent, see the table; quits from GRID World, continues on a rewards page), mouse and touch: point at a row and click it once; Left/Right or the arrows step a filter or a livery part. The prompts under the list name the buttons that work, Back among them.
- Look: the text pages are drawn by the menus' shared panel (`Screen::sheet` → `menu_panel::Painter`, the original's fonts and bars; [OPTIONS_MENUS.md](OPTIONS_MENUS.md) section 8). The page's facts stand above the rows.

## Career profiles by format

`career_screen::with_competition_format` turns the race profile of a drawn race into the event's discipline. Each line below is what it writes into the profile, so the free-race paths of these disciplines run the career race:

| Format | Profile |
|---|---|
| 1 single race | unchanged: the field as opponents |
| 2 demolition | `[drive] discipline = demolition_derby`, the field as opponents |
| 3 drift battle | `discipline = drift_battle`, the field as opponents |
| 4 Drift GP | `discipline = drift_grand_prix`; the field becomes virtual rivals (`drift_rivals` = field size, names from `[game] opponent_names`); no opponents, grid or teammate |
| 5 drift freestyle | as the Drift GP with `discipline = drift_freestyle`, and `time_limit` = the race's `time_limit_seconds` in place of laps |
| 6 pro touge | `discipline = pro_touge`, 1 lap, 1 opponent (the first field car), `grid_position = front` (the player is entrant 0 and has slot 0 [D]), `[ai] catchup = touge` |
| 7 midnight touge | as the pro touge with `discipline = midnight_touge`, plus `[game] subroute` 0 or 1 |

- `drift_base_result` is the sum of the race's `base_results` (database `event_race`), the base of the virtual race's estimates (DISCIPLINES §4.2). A Drift GP or freestyle with no positive sum falls back to the route's free-race pool.
- The results are written back through the shared post-race classification (`post_race::classification`): drift totals, touge points and Le Mans order. Before this change, the write-back read only the race standings.
- AUTHORED:
  - the midnight touge's direction, from the clock's sub-second nanoseconds. The original draws it from its own random source [not traced].
- Tests:
  - `every_career_event_is_offered_with_its_discipline` (ignored, needs the game) opens every career event (the Le Mans 24 tiers with Le Mans pending), checks each event's applied profile, and requires that every event not offered has fewer runnable pool layouts than races. The six events of no career tier (garage, skipfe, network, testdrive, freerace, first_race_event) are the front end's other modes.
  - `competition_formats_set_up_the_discipline` checks the per-format profile on a synthetic race.

## Running an event

1. **Draw** (F474, [V 0x67BC80], CAREER_RESEARCH.md §12.1): `career::field::draw_races`.
   - The pool is sorted stably: by `order_index` on a first entry, by the races driven per layout (`Career::layout_races`, saved) once the event has been paid [I: paid = completed].
   - Venues not taken yet come first, then the rest fills.
   - AUTHORED: the draw takes only the pool's runnable layouts (the rule above), so an event whose pool holds enough of them runs on those; the original draws from the whole pool. An event with fewer runnable layouts than races is not offered (F1370; before, an event was dropped when any drawn race was not runnable).
   - bmw_si_tour on a first entry: Nürburgring Sprint (3 laps), then GP reverse (2 laps).
2. **Field** (F474, [V 0x673F20, 0x663D40, 0x66D350], §12.2): `career::field::field`, built once when the event is entered.
   - One AI car per `event_driver` row (driver, team, livery); 20 cars in bmw_si_tour.
   - The player and the hired team mate take over the two lowest-index cars of a team drawn among the non-key teams with enough cars. The team mate keeps that car's livery; the player drives the car chosen on Select Car in the team livery (F798), or in the mod livery chosen for that model on the Car page (F1134); [I] the original's entry (0x664030) sets neither and its setter was not traced.
   - A team mate who is one of the event's drivers gives that seat to an `event_legend` driver.
   - AUTHORED: an AI car whose model the port cannot race drives the player's model in livery 0.
   - Ravenwest guest cars (F1134, CAREER_RESEARCH §12.2): once a rank has a finished event, the drivers of the first `primary_key` team take over a team's cars in `_hero` liveries until an event with them in the field is finished.
   - A Le Mans selection event has its own field and grid ("Le Mans selection events" below).
   - The AI races at the chosen difficulty ("Race options, first race and test drive" below) with `catchup = on` (F439), except that an own head-to-head event writes `catchup = h2h`. An own event also writes `[game] career_event`: with `opponent_drivers` and `teammate` it gives Ravenwest and a hired team mate in his favourite discipline their higher difficulty (AI_CHOREOGRAPHER_PORT.md §2.1, F1718).
3. **Grid** (F474, [V 0x5C7D40]): `career::field::grid` per race.
   - The player's slot from the race's pool row (`player_grid_position_base/range`).
   - Named drivers from `event_driver_grid_position`.
   - The others ranked by `n − 1 − trunc((n − 1) · clamp(skill + U(−0.2, 0.2), 0, 1))`.
   - AUTHORED: the uniform draw's formula, ties in field order, the clock seed of `series::Mt`.
4. **Race profile** `<data dir>/career-race.ini`: `route`, `car`, then the opponents in grid order (they take the free slots in car order):
   - `opponent_cars`, plus the new keys `opponent_liveries` (package index per car) and `opponent_names` (the drivers' names on the HUD and results);
   - `laps`, `opponents` (field − 1), `grid_position`, the AI and `[private]` sections.
   - The two new keys apply only when present, so other profiles are unchanged.
5. **Result**: when the race leaves to the menu (results Continue or Exit, Retire, Retire from Race), `career_screen::write_result` (Bevy `Last`, on the BACK_TO_MENU exit) writes `<data dir>/career-race.result`:
   - the classification in `post_race::table` order;
   - the player's driver aids at the end of the race.

   Closing the window writes nothing; the event stays in progress and resumes on the next start.
6. **Event in progress** `<data dir>/career-event.txt` (AUTHORED text): event, car, the field (`entrant` lines), the planned races (route, laps, slot, layout, field index of each race car) and the results so far. The screen adds each result when it starts again. It maps the race's car k back to its field entrant (AI driver and team, or the team mate) and counts the race for its layout.
7. **Payout**: after the last race, `career::apply_event(catalogue, career, event, results, settings)`, then `career::save::store` to `<data dir>/career.save`. The event file is removed only after the save is written.

Mapping to `career` types:
- `RaceResult`: car 0 is `Entrant::Player`. AI car k is `Entrant::Ai { driver: k, team: k }`: each AI car is its own team (AUTHORED; the career field's drivers and teams are not traced), so the Team Win Bonus is paid when the player leads the event standings.
- A car that is out (retired, wrecked, stopped, disqualified) is classified at its place with `finished = false`. `undamaged` is false when any damage icon of the HUD's dial is lit at the end of the race [D]: the result's flag +0x10 is the driver record's +0x1A8, which 0x650A30 sets from 0x640FD0 → 0x8EEF60 (docs/MECHANICAL_DAMAGE.md §4) when the results open (StatePostRace, 0x583B00). The original asks only for the player and the hired team mate (record +0x1C 2 and 1); any other driver counts as undamaged and has no such goal. A wreck is a separate line of the result (`wrecked`).
- `RaceSettings`: traction control on unless Off, steering assist = Stability Control, braking assist on unless Off, manual gears = manual gearbox (25 % and 50 % count as on). The star level, Pro Mode and head camera are the player's choice on Race Options. Normal, level 1, has a `rep_bonus_factor` of −0.1 [D], so F has −10 points at that level.

## New career and driver offers (Arc 1, F464)

A new save starts as the original's does [V 0x674610]: `Career::new()`, no team and no money. Own-team events stay closed until the team exists. The player drives **driver offers** for other teams, and the money they pay founds the team when the bank reaches `start_race_team` (40,000). Founding [V 0x674610 → 0x66F640] spends the 40,000, activates the team, grants the rookie licences in all three regions and gives the free `initial_vehicle_id` 43 (`bos`). The payout page then says so. Saves made with F424 (team already founded) load unchanged.

Driver offers on the home page, after the open events:
- **Which** (`Career::driver_offers_shown`, CAREER_RESEARCH.md §6) [V]:
  - three region slots (`tier.order_index` 0 US, 1 Europe, 2 Japan), one offer each, from the region's driver-offer tier of the player's rank there (the International offer tiers at overall rank 3);
  - a driven offer moves its slot to the next `driver_offer.order_index`, whether its objective was met or not, and after the last one to the first; time trials and speed tests take their turn;
  - the season's end moves every slot, a new licence sets its region's slot back to the first offer;
  - while Le Mans is pending, the Le Mans offer tiers are shown instead (`Career::lemans_offers_shown`, below).
- **Which the port runs** (`offer_runs`, AUTHORED filter):
  - the offer's car (`vehicle_livery` → `vehicle`) is in `series::RACEABLE`;
  - its one `driver_offer_track` race is on a surveyed layout and has laps, or a time limit when its event is a drift freestyle. The row's time limit counts for nothing else: offer 5 has a stray one of 4 s.
  - Every offer of the shipped data passes (test `a_new_career_drives_offers_until_the_team_is_founded`). A new career shows 2 (Lacetti, Washington), 15 (Porsche 911 at Jarama, finish 3rd or better) and 25 (350Z, Yokohama, beat a rival team).
- **Scenes.** In the 3D garage the career opens with a scene when one is due (GARAGE_WORLD.md "Presentations"): the first garage, the founded team's car, the second and third garage, the first sponsor. The founded team's name leads to its car, that to Team Branding, and Back or a choice there to GRID World.
- **First page.** After the first race and until the team exists the career opens on Driver Offers, and every offer leads back there. Back leads to the main menu [V, §16].
- **Row text:** "Race/Test for TEAM: EVENT - OBJECTIVE (fee, bonus) [car]". The team and event names are `db_*` language strings when present. The objective is in English (AUTHORED wording after `db_race_offer_*`).
- **Race offers:** since F474 the offer event's `event_driver` field [V 0x674020]. The player takes the lowest-index car of `driver_offer.team_id`, in the offer's livery; that team's other cars are AI team mates; the own team mate does not race. The grid slot comes from `driver_offer_track` `player_grid_position_base/range`. An offer of a Le Mans selection event (e.g. 15, lms_gt2) has the Le Mans field of the offer's car.
- **Test offers** (time trial, speed test): the port's Time Trial (no opponents) on the layout. AUTHORED: the original's test session is a separate mode.
- **Objective** (`rules::offer_objective_met`, [V] objective classes):
  - finishing place, including Le Mans: `place ≤ objective`;
  - no damage: finished without a lit damage icon (as for sponsors);
  - beat rival: every car of `objective_team_id` must finish behind (the field's teams since F474);
  - time trial: the player's best lap below `target_time_secs[star level]`;
  - speed test: the top speed at least `target_speed_mph[star level]`. AUTHORED: sampled once per frame from the player's velocity (`TopSpeed`).
  - The star level is the chosen difficulty's.
- **Pay** (`career::apply_driver_offer`) [V 0x678BD0, 0x652270]:
  - `per_race_wage` for a finished race, nothing for one that was retired from;
  - with the objective met, `objective_money_bonus` and `objective_reputation_bonus` with the race options' factor, to the offer tier's region;
  - no event prize or reputation pot.
  - The offer's page and Race Options show the reputation it would pay (`rules::offer_reputation`).
- **Files:** the event file has an `offer ID` line, and `best`/`top` lines after the race. The race result file adds `best SECONDS` and `top MPH`.

AUTHORED: an event's car is lent to the player. Buying a car (`Career::buy_car`) has no screen yet, and the `bos` is not an entry car of any raceable rookie event.

## Race options, first race and test drive ([F1868](../log/F1868.md))

### What the original does

Sources: `system/flow.bin` and `states.bin` (screen ids below), the database, and static reads of the
unpacked executable.

**Race Options** (`event_options`, ScreenPreEventOptions [D]).
- It opens before every own event, driver offer (`do_event_options`), head-to-head
  (`h2h_event_options`, without the reputation figure) and Le Mans entry (`event_options_lm`), after
  the car is chosen. It does not open again between the races of one event.
- Rows on show: Difficulty, Pro Mode, Locked to Head Camera, Driver Assists, Go To Race (the default).
  Grid Position and Realistic Damage exist on the page but are hidden (`visible=false`). With extra
  content on, DRIG shows Realistic Damage ([CUT_CONTENT.md](CUT_CONTENT.md) section 6.6).
- The choices are profile values (`difficulty`, `pro_mode`, `head_camera`), so the next event opens
  with the last ones.
- Difficulty: Basic to Extreme, and Ninja once the final head-to-head is won. `ai_ratio` comes from the
  `difficulty` row of the event tier's rank and the star level: Normal is 0.575, 0.606, 0.642 and 0.675
  from rank 1 to rank 4 [D].
- Until the team is founded, own events and driver offers run 0.05 below that value (`[game]
  career_no_team`; [AI_DRIVER_PORT.md](AI_DRIVER_PORT.md)) [V 0x4037C0, 0x628F20].
- The final head-to-head holds its difficulty (`IBDisableDifficultyInFinalHeadToHead`;
  `StateH2HSetupEventOptions difficulty=4`) [D]. [I] The held level is that 4, Extreme.
- Pro Mode counts in game mode 0 only (0x4CAD50) [D]. It leaves no Flashbacks and pays the whole
  Flashback Bonus (FLASHBACK.md), hides `restart` and `exit_confirm` (Quit to Garage) in the pause menu
  (0x54C870), `restart` on the wreck screen (0x54F3C0) and the Exit pill of the results (0x54DD70). The port's own
  restart key R does nothing in Pro Mode.
- Reputation: +20 % for Pro Mode, +10 % for the head camera, and the row's `rep_bonus_factor`
  (CAREER_RESEARCH.md §3.2).
- The page is the glyph `pre_event_options`, Driver Assists `options_driver_aids`; both ask for the
  zone's `_sub` camera [D]. A driver offer's pages stand in GRID World's zone 2, those of one's own
  events, head-to-heads and Le Mans in the cars' zone 6 [O recordings of 27 December 2026].
- The rows are in a `stacker_top`, so the two hidden ones leave no gap. Difficulty has ends
  (`wrap="false"`), the other values go round.
- Under the rows are plates as wide as their texts (`race_options_info`, `race_options_rep`). 0x51ED90
  fills them, also in the page's update [D]:
  - the Flashbacks that the difficulty and Pro Mode leave (0x4D5420);
  - the reputation at stake with the settings' factor on top. An offer has its
    `objective_reputation_bonus` (0x639690), an own event the first place's part (0x665460) of the pot
    it still has (0x65F130). A head-to-head shows none (`reputation_enabled=false`);
  - the prize for the first place (0x4DB140), only on `event_options_lm`, whatever the settings.
  Recorded: the 24 Hours at Normal 27.000 and $200.000; offers 203, 135 and 162.
- Driver Assists repeats the reputation plate (`show_reputation`), except after a head-to-head, on
  Race Day and for a test drive.

**First race**, "Licence Qualifier".
- The main menu's career button asks `is_first_career_race` (0x57B660 → 0x4C7250). Until
  `done_first_career_race` is set, 0x4C72A0 sets game mode 6 and clears the retired flag (+0x28E0), and
  the flow goes straight to the race: no options page and no introduction of the cars [D].
- Class of mode 6: constructor 0x63F9D0, vtable 0xCE91C8. Start 0x6467E0 takes the layout from the
  event's `event_track_pool` row; 0x65F950 builds the field: `vehicle_livery` `vip_hero` for the player,
  then one car per `event_driver` row in that row's livery; laps 0x65FBF0 [D].
- Data: event 82 `first_race_event`, tier 43 (rank 1), San Francisco Grand Prix (`usa/san_fran`
  Route_0), one lap, grid position 5 of 10, nine named drivers, no prize money and no reputation pot.
- The difficulty is Normal whatever the profile holds (0x57FF90) [D].
- StatePostRaceExit::enter (0x584AF0, at 0x584D5E → 0x4C72C0) sets `done_first_career_race` unless the
  player retired (StateRetireRace::enter 0x585E00 sets the flag). After retiring the flow returns to
  the main menu (0x57BBC0) and the race starts again next time [D].
- Pause menu `pause_mainmenu_intro_race`: the career's without Sponsor Objectives. Wreck screen
  `intro_terminal_damage`: Restart and Replay only [D].
- The main menu's subtitle reads "Begin your career" until then (0x5000A0).

**Test Drive** (`select_track`, ScreenTestTrackSelect) from the car page (`view_vehicle_buttons`):
Track Region, Track Select, Track Type, Ghost Car, Track Leaderboard, Driver Assists, Continue, with the
personal best and the world record of the layout. It runs in game mode 4 (constructor 0x666150, event 80
`testdrive`): alone, without Flashbacks, with the pause menu `pause_mainmenu_test_drive` [D].

### The port

`career_screen/options.rs`.
- **Pages.** `Page::Options`, `Page::Aids` and `Page::TestTrack` are lists of the career screen like
  the others. Choosing a car or accepting an offer opens Race Options. Driver Assists are the ones Race
  Day edits, saved in `settings.ini`.
- **Save.** `first_race_done` and `race_options STAR PRO HEAD`. A save without the first key is past its
  first race when it has earned, owned or driven anything (AUTHORED).
- **Race profile.** `[game] career_mode` (`event`, `first_race`, `test_drive`), `career_rank`,
  `career_star`, `career_pro_mode`, `career_head_camera`, and `[ai] difficulty` with the rank's own
  ratio plus `[ai] star`. The star is named because the ratio does not tell it at rank 4: Basic is
  0.575 there, nearer to rank 2's Normal. The race no longer opens on its own options panel.
- **Race.** `Rules::flashbacks` sets the Flashbacks, `Cameras::lock_head_cam` holds the view (a car
  without a head camera keeps its views), and the result file reports the real settings, so the payout
  counts them.
- **First race.** Its result is not paid; `end_first_race` sets the flag when the player finished. The
  engineer speaks the `IntroRace` lines.
- **Test Drive.** The race gets no `--career-result`, so it cannot touch an event in progress, and the
  player returns to the car's page. The car wears its livery, dirt and dents. The layouts are every
  circuit of the three regions (AUTHORED: the original's track list was not traced).

Not in the port: the film before the first race (row 741), the garage presentation after it (row
772), the ghost car (row 62), and the times and leaderboard on the track
page (row 773).

Diagnostics: `GRID_CAREER_AUTO=first` starts the first race; the other values skip it.

## Points, standings and bank lines (F475)

- **Points column.** An own-team event's race profile carries `[game] points = 20,18,…`: the event's `points` table (`event.points_id`; bmw_si_tour uses table 6, US_Rookie, 20,18,16,…) [D]. Driver offers and head-to-heads write none. grid-app reads the optional key (`Settings::points`) into `post_race::RacePoints`, and the race results show `points[position − 1]` (0 past the table) in column 4, the team column. Le Mans classes keep that column. The header is `post_race_positions_table_points_column` [D]. The language file has two entries for that id, "Points" first and "Penalties " second; the reader keeps the first, as the original's lookup 0xB04BC0 does (it scans the hash bucket forward and returns the first matching id, F1369) [V]. So the original shows "Points"; the Broski readme's "Penalty" label is not what these files show (row 157; the owner decides with the UI restoration whether anything changes, docs/OWNER_QUEUE.md). Where the column sits is [I].
- **Event standings.** During an event the event page lists the standings so far: `rules::standings` over the results with the event's points table, dense ranks, names from the career field ("You", the team mate's name, "Car N" for the F424 field). The original's strings are `driver_event_standings_title` "Event Standings" and `_subtitle` "Drivers" [D]. The original's standings screen and its Teams page are not ported.
- **Rival tag (F786).** An own-team event's race profile carries `[game] rival = leader` in the event's first race and `rival = K` in a later race, where K is the race car number (1 = first opponent) of the event standings leader; nothing when the player leads or the leader does not start. `career_screen::rival_line` feeds `name_tag::RivalRule::for_event_race` (F785, [D 0x6BCE60, 0x6BD0B0]). Driver offers write none.
- **Bank lines.** After the Total, the payout page shows "Balance:" (`bank_rewards_balance_desc`) and "Season's Earnings:" (`bank_rewards_season_earnings_desc`) [D strings]. `Career::season_earnings` is new and saved (key `season_earnings`; older saves read 0). Each event, head-to-head and driver-offer payout adds its money total, and `end_season` clears it. Where the original keeps this sum and when it resets were not traced [I].

## Flashback Bonus and bank rows (F494)

- Each career race writes `flashbacks USED MAXIMUM` to `career-race.result` (the race's flashback manager at the finish), the event file keeps it after the race's `result` line, and the log line `drive_career event=race_result` names both.
- The payout adds per finished race `(maximum − used) × flashback_bonus / maximum` (the whole bonus with no flashbacks), `flashback_bonus` from the `difficulty` row of the event tier's rank and the race's star level (`rules::flashback_bonus`, `Payout::flashback_bonus`), for own events, won head-to-heads and driver offers [V 0x66DB80, 0x6A22A0, 0x652200]. It counts in the money, the Total and Season's Earnings.
- The payout page lists the bank rows in the original's order (0x555620): Prize Money, Sponsorship Money, Team Win Bonus, Flashback Bonus, then Teammate Prize Money only with a team mate. Head-to-heads and driver offers show their own first rows, then Flashback Bonus; a driver offer has the Team Win Bonus row before it, at 0. Every amount is converted to the player's currency (CAREER_RESEARCH.md section 15).
- Not ported: the original counts Season's Earnings in a leaderboard entry (CAREER_RESEARCH §3.1); the port's `Career::season_earnings` gives the same sum. The balance shown before the team is founded (+40,000) is not copied.

## eBay Motors (F487)

- Once the team is founded, the home page has "eBay Motors: used cars" and "eBay Motors: sell a car".
- **Used cars:** the three Buy It Now offers (CAREER_RESEARCH §13.2) for every purchasable model
  that the open events race and the team does not own. Each row shows mileage, events, wins,
  wrecked count, performance and price. Selecting a row buys the car (`Career::buy_used`).
  Which models the original lists was not traced (AUTHORED: the open events' cars, as its
  "Buy On eBay" on an event's car list [D]).
- **Sell a car:** each team car is listed for 4 events, starting at the dealer's `sale_price`,
  with the new price as the fixed price (AUTHORED: the port has no price entry; the original lets
  the player choose). A listed car shows its state and current bid.
- **After every paid event and driver offer** the auctions step (`Career::ebay_after_event`) and
  the payout page lists each listing's news ("sold for $…", "no bids yet", …). The original shows
  these as popups and completes a sale when its popup is acknowledged; the port completes it at
  once.
- **Event car:** an owned model among an event's raceable cars is the player's car. Otherwise the
  first raceable model is used, as before (AUTHORED: the port does not require owning one).
- The free founding car (`bos`) therefore drives events 1 and 27.
- Not ported: the bought car's performance and damageability effect (§13.4).

## Routine B and class positions (F495)

- `apply_event_in_classes` takes each car's `vehicle_class_id`; the screen gives the class of each field entry's model (AUTHORED: the first vehicle row of the stem; the original reads the driver's livery row). The F424 field has no entries, so every car counts in one class there.
- Events of `le_mans`-region tiers (the Le Mans 24 Hours, 13–16) are paid by routine B: class position, the team win within the class, reputation from the whole pot without depletion, no head-to-head unlock. `use_lemans_selection` events (routine A) also use class positions (CAREER_RESEARCH §3.4).
- Since F507 the screen offers the Le Mans selection events (next section).

## Le Mans selection events (F507)

- `use_lemans_selection` events are offered: the Le Mans Series (31, 35, 50, 51) and, while Le Mans is pending, the Le Mans 24 Hours (13–16, time-limited, 720 s). `lemans_series` picks the field: the 24 Hours rows (`lemans_24` = 1) for `le_mans`-region tiers, else the Le Mans Series rows (`career::field::is_lemans_24`) [I: the original passes the career +0x50 byte to 0x663860].
- The field and the grids (`career::field::lemans_field`, `lemans_grid`; CAREER_RESEARCH.md §12.2) [V 0x663860, 0x5BDCF0]: the player and the `lemans_restrictions` rows of the player's car, each rival with name, team and livery. The hired team mate takes the seat of the row marked `teammate_replace` in an own-team event, in the player's car model. Each race of the event draws its own grid: sorted by class, the player anywhere in theirs.
- Before (until F1867) the career used the free race's field and grid: rivals were "Car N", nobody drove for the own team, and the player always started at the front of the class.
- The race profile is the ordinary field profile plus `[game] series`. The series gives the race its classes, the results' Class column and, for the 24 Hours, the time limit (docs/LE_MANS.md); the cars, liveries, names and the grid come from the profile. The event file keeps `lemans SERIES`; an older file's seed is read over.
- The player's car: any car of the event the team owns, or the driver offer's car.
- Payout by class position (routine B for 13–16, routine A with class positions for the Series) with each car's model class.
- Shipped data (test `le_mans_selection_events_build_their_fields`): every one of the eight events builds its field for each of its cars, 13 to 17 cars of several classes.
- In the app (F507, unattended, muted; with the older field): event 31 in the Spyker. Each race rebuilt the career's 16-car grid from the profile's seed (player slot 10), and the results showed the Class column (LMP1, LMP2, GT1, GT2).
  - The player finished 5th and 9th overall, then wrecked on lap 1 of race 3.
  - With 17 points against 13 for the best other GT2 car, the payout was class position 1: prize 150,000, the class team win 150,000, and a Flashback Bonus of 24,000 (2 finished races × 12,000).
- Unattended checks: with `GRID_RESULTS_CONTINUE`, a scripted race now retires from the wreck screen and confirms (post_race diagnostics), so a wrecked career race still reports its result.

## Season end, Le Mans entry, team name and livery (F774)

The original's flow ([D] `flow.xml`/`states.xml`, [I] for the code addresses in CAREER_RESEARCH §2.3–§2.4):
- **Team name.** Founding the team opens the PC keyboard page (`edit_team_name_pc_title`); the port lands there whenever the team is founded and unnamed. Typing: letters, digits, space and `-.&'`, Backspace deletes, at most 20 characters (AUTHORED limit), no leading space; OK takes the name (the original's default `default_player_team_name` fills an empty entry). My Team gains "Change Name", which reopens the page with the current name.
- **Team Branding** (`team_management_design_livery_button_*` → `livery_designer`): pattern, the three colours and the number cycle through the shipped livery tables (`Catalogue.livery_choices`: the designer's pattern, colour and number rows); Confirm saves `Career.team_livery`. Own-team events race in it since F798: the race profile gets `[game] team_livery`, and the player and the team mate drive their model's `livery_user` body with the pattern tinted by the three colours (docs/TEAM_LIVERY.md). Since F816 the pill carousel of the part under the cursor turns under the panel (the original's `livery_editor_root` pills through hud's fe3d materials, docs/LIVERY_CAROUSEL.md); the rows still name the choice by id and RGB. The car preview in the garage is not ported (docs/GARAGE_WORLD.md).
- **Livery carousels (F807)** [V static]: the original's "colour grid" is one 3D carousel of pills per part (`PatternCarousel`, `NumberCarousel`, `Primary/Secondary/TertiaryColourCarousel`; PrimaryColourCarousel vtable 0xCCD6C0). A carousel's index is the row's `order` − 1 (0x4C97B0 index → id, 0x4C9720 id → index; counts 0x5E8F30, 0x5E8F60, 0x5E8F90), so its order is the port's `order` sort. The CarouselBase update 0x500E40 adds the input step and does not wrap: at either end it plays `dead_end` and holds. Ported: Left/Right on a part row step it the same way (`step_livery`; `item_discrete` on a change, `dead_end` at an end). Select still cycles forward with wrap (AUTHORED, port-only, for the mouse). Randomise (`livery_buttontext_randomise`, info button 4 of `l_d_main_menu`): the main menu's 0x5043F0 plays `randomize` and draws pattern, number and the three colours in that order, each `range(0, count)` (0xA683E0, upper bound exclusive) through 0x4CF9E0, 0x4CFA10 and 0x4CFA40, applied by 0x4CF990; the colour menu's 0x504230 redraws the colours only. The port has the main-menu variant as a row (`randomise_livery`, clock seed AUTHORED). Undo (button 3) is not ported: Back already discards the draft. Test `livery_carousels_clamp_and_randomise_picks_from_the_tables`.
- **Le Mans entry.** After the fourth counted entry of a season the career is `LeMansPending` (`Career::season_state`). GRID World's Race Events and Driver Offers rows then open the Le Mans page (`lemans_select`): Driver Offers lists the Le Mans offer tiers (`lemans_offers_shown`, from 0x651A10), Team Entry opens the Le Mans region's events, Skip asks `confirm_reject_lemans`, and Yes runs `Career::refuse_lemans` (0x4DBAD0). Back from the Le Mans offers or events returns to the Le Mans page. A taken Le Mans driver offer runs through `lemans_plan` with its seed, like a team entry.
  - Recorded [O, 29 December 2026], the pages opened by name with the season set to four entries: the first visit plays the film for 23.2 s before the buttons Driver Offers, Team Entry and Skip Le Mans 24hr appear. Team Entry leads to the car choice, a bought car to Race Options, Go To Race to the race [D `flow.xml`]; the race has its ordinary grid intro [O].
  - The field for the Panoz has the 17 cars of the port's `lemans_field`, the player on place 12 within the GT2 cars. After the race: results (Continue, View Replay), Event Standings for drivers and teams, Sponsor Objectives, Bank Account, then the end of the season. A retirement pays nothing (all lines 0), gives no reputation, and is the season's fifth entry.
- **End of season.** When the season has ended (the 24 Hours driven or refused), the screen lands on End Of Season (`season_end_info`): the season number and its totals (event wins, money won, reputation earned; `eos_*` headers). Continue runs `Career::end_season` (archives the season, keeps the totals as last season's, clears the counters, season + 1) and shows Start Of Season (`season_start_info`; on the text page with last season's totals), then GRID World. In the garage both are the original's glyph `end_of_season` (`garage_menu_pages.rs`, F1961). Since F792, Continue first shows Driver Rankings and Team Rankings (below).
- Every step saves the career and logs a `drive_career` line: `team_named name=…`, `team_livery`, `lemans_refused`, `season_ended season=N event_wins= money_won= reputation_earned=`.
- **Licences** need no save field: the tiers stay on the port's live-rank rule; CAREER_RESEARCH §14.1 traces where the original keeps the licence array.

## Rankings: the season leaderboards

The model is `grid_tools::career::leaderboard` (CAREER_RESEARCH §7): the lists are built when the team is founded (an older save gets them on load, `Career::ensure_leaderboards`), updated by every event, driver offer and head-to-head before the money reaches the bank, and saved as `lb_counter` and `lb_driver` / `lb_team` lines.
- Driver Rankings: place, driver and team, reputation, and the change of place since the last update in brackets [I: the original's change marker was not traced]; table title `driver_leaderboard_table_title2` (All Time Standings, since driver values are never reset [I]).
- Team Rankings: place, team, season earnings; table title `team_leaderboard_table_title` with `driver_leaderboard_table_title1` (After N Events, N = the season's counted entries [I]).
- 12 rows on show (`IBLeaderboardList visible_items=12`); a page opens, and Find puts the found row, 7th from the top (`find_offset=6`) [D]. In the garage the table is the original's own (`garage_menu_rankings.rs`, F1961): the keys move the chosen entry, the wheel or a finger the list. On the text page Previous and Next stand in for the scrolling (AUTHORED). The player's row starts with `>`.
- After End Of Season the two pages come before `Career::end_season`, which returns the team earnings to 0 (the original's flow: `season_end_info`, `eos_driver_leaderboard`, `eos_team_leaderboard`, `season_start_info` [D]).
- **Hire driver** (F1134, [V 0x546ED0]): the in-season Driver Rankings show a Hire driver row while the team has a free team mate slot; it lists the drivers on show (not the player or the team mate). Picking one is turned down (`leaderboards_driver_not_hireable` with one of three lines), fails for money, or opens the Team Mate page on that driver alone, which asks before it hires, as in the original. Rules: CAREER_RESEARCH §7.
- **Speech** (F1134, [V 0x59B3B0]): opening the in-season Driver Rankings picks the milestone or climbing line and saves the best place (`lb_best_driver`); the guide speaks it (CAREER_GUIDE_SPEECH.md).
- **Livery** (F1134): the Car page of a model a mod adds liveries for has a Livery row stepping through the team livery and each mod livery; the choice is saved per model (`mod_livery` lines) and the player's car in that model wears it (docs/MODS.md section 5).
- Checks: the ignored test `a_seeded_season_walks_le_mans_and_the_season_screens` walks End Of Season → Driver Rankings → Team Rankings → EndSeason; `tools/career_loop_smoke.ps1 -Season` expects `page=rankings:drivers:` and `page=rankings:teams:`.

## International head-to-head unlock (F514)

- Winning a head-to-head of the International region (event 78, the final) runs `Career::unlock_all_cars` (0x674810 → 0x65AD90). Every purchasable vehicle not yet owned joins the garage with a fresh record. Livery 0 is AUTHORED; the original sets none. The payout page says how many cars joined ("Every car is unlocked: N join your garage.", AUTHORED text; the original shows no popup).
- Not ported: the bonus unlocks of 0x65ABE0 (`bonus_vehicle_unlock`).
- The original gives no car for a single head-to-head: it never reads `head_to_head_rewards` (CAREER_RESEARCH §3.3). With extra content on, DRIG does ([CUT_CONTENT.md](CUT_CONTENT.md) section 4.1).
- Events 73, 75 and 77 are offered since F520 (car-series made their layouts race; checked from the career side in F522): 73 Viper on Washington route_0, 75 350Z on Haruna route 9, 77 787B on Haruna route 4, each a single race against one AI car.
  - Payout as the original: `prize_money_for_first` (1,000,000, 500,000 and 2,500,000) on every win, nothing on a loss, no reputation, and no car unlock outside the International region. Test `head_to_heads_73_75_77_pay_their_prize_and_78_unlocks_every_car` covers this on the shipped data.
  - 75 is a `Midnight_Touge` event: one run with civilian traffic (TOUGE.md §8), in the port too; the first car home wins.

## Head-to-heads (F478)

- **Offered** once `Career::event_open` opens them: after every other event of the tier is won (0x656D40) [V; I "won"]. The label reads "Head-to-head: <event>". On the purchased data the port can run 69, 70, 71, 72, 78 (the International final) and 79. 73, 75 and 77 drop out because their layout or car cannot be raced in the port. 76 is a drift battle (`competition_format` 3).
- **Field** [V 0x66D1C0]: the event's `event_driver` rows, one rival in every shipped head-to-head, plus the player. Nobody's car is taken over and the hired team mate does not race (`field::field`). The grid uses the usual `field::grid`, so the race is a 2-car race with `opponents = 1`. No `points` key is written.
- **Payout** [V 0x6788D0]: a win pays `prize_money_for_first` and no reputation; the International head-to-head completes the game (`game_completed`). No reward page follows the closing scene (docs/DISCIPLINES.md section 7): GRID World opens [V recorded 27 December 2026].
- Not ported: the completion video.

## Team mate and sponsors (F466)

Two home-page rows once the team exists: "Team mate: NAME" and "Sponsors: N received, M placed".

**Team mate page** (`Career::can_hire`, `team_mate_search`, `hire_driver`):
- **When** [V recorded]: hiring opens with the first Pro licence (two garages). Once, after the second garage's scene, the way to GRID World leads over this page (`force_buy_team_mates`); hiring or Back goes on to GRID World. Before that the page says "We're not ready to hire a team mate yet…" (`team_mate_noccess_subtitle` [D]).
- **Applicants** [V 0x662850, 0x662AB0]: the `driver` rows with `can_be_hired` of the ranks and regions the licences opened (`Career::team_mate_pool`; 131 at the founding, 345 in all). The `team_mate` table is not read by the original.
- **Search** [D 0x551270, 0x4E6F40, 0x6630D0; filter 0x638A60 V] (`career::team_mates`, `Career::team_mate_search`): a signing fee range (`team_mate_fee_range`), a region or any, and a share of the winnings (0-10%, 11-20%, .. 71-80%). It shows the first three of the pool in the pool's order. When nobody fits, the fee range widens by 5,000 and the share by 5 percent on both sides until somebody does; at the widest the region is dropped too.
- **Hiring** [V 0x6994E0]: pays the `signing_fee` once (only if affordable) and replaces any current team mate with no refund. The team mate keeps `winnings_percentage` % of his own prize money [V], so the team gets the rest (Teammate Prize Money).
- **The page in the garage** (`team_management` glyph; `career_screen/team_mate.rs`, `garage_menu_pages.rs`) [D 0x54ECA0 and the glyph's events]:
  - Without a team mate, or for a driver chosen in the Driver Rankings, it opens on the applicants (`first_enter`). With one it opens on his card and chart (`enter`).
  - Button 3 "Fire and Replace" brings the three filters (`search`); Left and Right or their arrows change the chosen one; Select searches and the three results come in (`results`); Back leads one step back (`search_cancel`, `search`). While button 4 is held at the results the chart is that of the present team mate; a click on its hint turns that on and off (AUTHORED).
  - Select on a result asks (`team_mate_hire_confirm_*`, `team_mate_replace_confirm_*`); Yes hires, and the card moves up to the present mate's place (`select_1` to `_3`).
  - A card shows the name, flag, rank, best discipline (`favourite_discipline_id`), signing fee and share of the winnings (0x526220) [D].
  - **Chart** [D 0x641FB0]: five slices of 0 to 100. Aggression is `ai_driver.Aggression`, Reactions the mean of `Speed_In` and `Speed_Out`, Awareness the mean of `Reaction` and `Variance`, Consistency `Mistakes`, Skill `driver.skill`, each with a random step of -5 to 5. Which value a slice shows is read off one picture of the original [I]. The original draws the step when it makes the profile; here it depends on the driver alone, so the save needs no place for it (AUTHORED).
  - A slice's points farther than `ScaleThreshold` from its tip are moved out by `Scale` (`fe3d_colour_scale`); `Scale` and the colour come from the event `pie_size` (`FEEVENTPLAYTOFRAC`): the value's share of its 10/3 frames, 0.1 to 1.0 of the full size, over 0.7 s [D].
- **In the race:** since F474 the team mate drives the second car of the player's team in the career field, under his own name. The result marks it `Entrant::TeamMate` (token `t`), so his prize share, the team standings and his sponsor objectives count. Event files from F466 keep the AI car 1 rule (`TEAMMATE_CAR`). Driver offers have no own team mate [V 0x674020].

**Sponsors page** (the sponsor designer since F808, `sponsor_designer` [V static]):
- **Slots**: eight rows in the designer carousel's order (0x4CB690: index 0 = Major, 1–7 = Minor 1–7; `state::SPONSOR_SLOTS`), each with its sponsor (`db_<sponsor>` when the language has it), objective and money per race, or "empty". Selecting one opens that slot.
- **A slot** (`s_d_available_picker` and `s_d_replacement_sponsors`): Replace rows for every available offer, best first; Remove and Swap only when the slot holds a sponsor (enable checks 0x5093B0, 0x509420). With no offer available it shows `sponsor_no_available_offers_title` / `_subtitle` (the original's `s_d_no_offers` popup when Select finds none, 0x522770). AUTHORED: the port shows the slot's actions as rows of one page; the original keeps the slot carousel and opens the replacement list on Select, Remove on button 3 and Swap on button 4.
- **Available offers** (0x4ED0B0): every received offer (`event_sponsor_offer`, unlocked by finishing 1st–3rd [V]) not in a slot, sorted by `money_reward` (comparator 0x684110, list reversed: most money first). [I] The comparator first ranks offers by an unidentified flag (+9) and breaks equal money with a string compare; the port keeps arrival order for ties (AUTHORED). `Career::available_sponsors`.
- **Replace** (`StateSponsorDesignerFlipCurrentSponsor`, enter 0x5866C0, `update_text` handler 0x5867D0): the chosen offer goes in the slot (0x4E6EE0); the slot's previous offer becomes available again. `Career::place_in_slot`.
- **Remove** (0x522940 → 0x522490, link `empty_slot`): the `s_d_clear_confirm` Yes/No popup (`sponsor_empty_slot_confirm_title` / `_subtitle`, `overlay_on` / `overlay_off`); Yes empties the slot (flag +0x494 from `StateSponsorDesignerUndo` 0x5792F0, acted on by 0x509030 with 0x4E4A80). `Career::clear_sponsor_slot`.
- **Swap** (0x522970 → 0x522530, link `swap`, then `s_d_swap_view`): pick another slot; the two slots exchange their offers, an empty one included (0x5317E0, two 0x4E6EE0 calls). `Career::swap_sponsor_slots`.
- **Best-sponsor fill** (`StateApplyBestSponsor`, enter 0x509930): with nothing on the car the best available offer goes in Major. The flow runs it in the first sponsor presentation (`*_first_sponsor_speech` → `apply_first_sponsor`); the port runs it in `apply_event` when an event brings the career's first offers ([I] when the presentation plays). `Career::apply_best_sponsor`.
- **In the garage** (`career_screen/designers.rs`, LIVERY_CAROUSEL.md "In the garage") the page is the original's: the slots are a ring of pills, Select lists four offers at a time, button 3 removes, button 4 swaps. The rows above are the text page of devices without the garage. An offer has the mark `sponsor_new` until the list has shown it once (AUTHORED: when the original takes it off is not known; save line `sponsor_seen`).
- Not ported: the logo variant per slot (root +0x4A4, clamped to the sponsor's `num_logos` by 0x4CB560) with the arrows beside the logo, and the logos on the car (0x4E6DF0 hands each slot to `LiveryEditorPlugin`).
- Tests: `sponsor_designer_slots_place_swap_and_clear` (grid-tools), `the_sponsor_designer_lists_slots_replacements_remove_and_swap` (grid-app, purchased data).

**Per-race sponsor pay**: after each race of an own-team event, the event page lists each placed sponsor's objective for the player and the team mate, and the money that race earned (`Career::sponsor_pay`, [V 0x66DB80, 0x652010]: `money_reward × 2 in the major slot × (player met + team mate met)`). The money is paid with the event, as Sponsorship Money on the payout page. The no-damage objectives fail when a damage icon of the HUD is lit at the end of the race [D].

## The car cards' fan (F2034)

View Cars, Select Car and the Le Mans team entry show their cars as cards of glyph `car_sel_panes` (feNonPersistentDatabase): 21 `car_select_fob` and 21 magnets `m0` to `m20`. `ScreenVehicleSelect*` in `states.xml` names their events in `pane_control`.

- [D] The cards are a ring. Card `i` hangs on magnet `(i - front) mod count` (0x492580); a list longer than `max_pane_num` (21) is cut (0x484DE0).
- [D] A press sends every card one event and a fraction (0x4924C0, 0x492420). The new front card gets `next_activate` or `prev_activate` with fraction 0. A card that passes the front on the way gets `..._activate_deactivate` (0x484E80), every other `play_to_pack`.
- [D] The fraction of the k-th card behind the front is `1 - (k - 1) / (max_pane_num - 2)`, kept within 0 to 1: the first behind it is folded most.
- [O] The events turn the card's `animhelper` within 0.3 s; `PLAYTOFRAC` runs to a frame between 0.5333 and 0.7333. The frame is `min` + (`max` − `min`) × fraction, as for the race display's `FEEVENTPLAYTOFRAC` ([FRONT_END_FLOW.md](FRONT_END_FLOW.md)) [D]. `osd::Event::with_share` sets it.
- [O] The whole fan opens in 0.5 s and closes in 0.25 s (`car_sel_panes_root`, magnets' places and turns).
- [D] `flow.xml`: View Cars asks for the region first (`vehicle_region_select`; an empty one answers `no_vehicles_in_region`). eBay offers are reached only from a car the event sells (`buy_vehicle_buttons`), up to three of that one model; the port does the same where it draws the cards, but does not ask for a region (row 952). `wait_garage_car_load` loads the selected car into the garage before `view_vehicle` shows it.
- [V] The car in the garage follows the cards (`vehicle_select_change_car` 0x53F250). A card that rests for more than 3 s (0xCC3BF8) while another car stands there sends `vehicle_load_request` (0x524BB0); a turn starts the time anew. Button 3, on a car of one's own only (+0x3FA), sends it at once and answers `view_car`.
- [D] `view_car` leads through `car_unlock_prepare` (black in 0.5 s) and `wait_garage_car_load` to `view_vehicle`, a `StateGarageSkipablePresentation` with the four cameras of `car_unlock`, and back to the page.

The port draws it with `career_cards.rs` (the glyph and its events) and `career_screen/car_pages.rs` (which cars, their figures and buttons):

- Select Car, View Cars, a car's buttons and the Sell Car question use it. Select Car stands on zone 6's magnet. View Cars and its buttons stand in zone 23. The region page there (`car_region_select` at the garage's node `car_region_sel`) is three cases, glyph `car_sel_case`; `show_screen` opens one in 1.2 s, and the opened case holds the cards' place (`magnet=carselect`) and its own camera (`camera=car_region`, field of view 39.43 degrees; style `select_car_region`, 0.7 s) [D]. The port always opens the first case, because it does not ask for the region (row 952). Choosing a case also sends it `case_forward` (0x50C020), which brings it 4.18 units nearer to the camera; the way back undoes it (`case_back`, 0x5249D0) [D]. Without the garage the text pages stay.
- `career_enter`, `open_career` and `career_exit` open and close the fan; `open_career` gets each card's share as a turn does [I]. View Cars' own `open` is slower (0.6 s instead of 0.5 s); the port uses the same events for both [I].
- `arrows_in`/`arrows_out` and `buttons_in`/`buttons_out` slide the arrows and the buttons in and out, and `next_pane`/`prev_pane` nudge an arrow [D]. The buttons take the arrows' place [O].
- A car's picture (`car_renders`) is bright after `owned` and a flat dark shape after `not_owned`; the original sends the second for a car the team does not have (0x552010) [V]. The recording of 27 December 2026 shows it on a Plymouth AAR Cuda with "List Price" [O]; the port's shape has the same tone (96 of 255 against 92) and edge.
- The glow of the plates and arrows swells and fades: `g_level` + `g_variance` × the pulse at `g_rate` ([fe3d.rs](../crates/grid-app/src/fe3d.rs)) [D]. The arrows are nearly all glow (`GlowAmount` 0.9). The maps of dirt and pattern lie in `b_persistent.pssg`; the two databases hold 4 by 4 stand-ins of the same names [O]. With a stand-in a material counts as dirty all over, and what glows stays dark.
- The words on a card are Sale Value, Discipline (`db_<vehicle_class.type_string_id>`), Top Speed, Acceleration, Grip and Brakes [O].
- A chosen car is asked for at once (0x53A580) [V]. Race Options has View Car too when a car of one's own enters the event, and not for a driver offer [O].
- The car on show and View Car: `Screen::rest_car`, `chosen_car`, `view_car`, and `garage_floor.rs` ([GARAGE_WORLD.md](GARAGE_WORLD.md) "The car on show"). In View Car the player may turn round the car: `career_screen/look_input.rs`, [GARAGE_WORLD.md](GARAGE_WORLD.md) "The free look" (AUTHORED).
- In Select Car, Select enters the event with an owned car. For another car it brings the buttons Buy New and Buy On eBay.

## The eBay pages

`garage_menu_pages.rs` draws `ebay_buy_car` and `ebay_sell_car` (feNonPersistentDatabase) before zone 6's `_sub` camera, on their own magnets [D].

- Buying: up to three offers of the one model that was in front, each an `ebay_auction_item` with the car's picture, seller, mileage, event wins, events entered, wrecks and Buy It Now price. Compared with the two pages of the recording of 27 December 2026 [O].
- The four figures: mileage without a thousands separator, event wins, **events entered** and wrecks (0x512550). The page of one's own car has race wins in that place [V].
- An offer's picture wears a livery its seller drives in `event_driver`, drawn by a generator with the seller's id as seed; a seller without a race in this model shows any of the model's liveries (0x4EE920). The grounds are seven, no two alike on a page; the last offer takes its first, by the listing's number (0x552580, 0x4E3580). For one's own car it is the team's livery, and a ground from the vehicle's id (0x4C7870) [V]. All six recorded offers come out right, history, livery and ground (`ebay_offers_look_as_recorded`).
- The chosen offer and the chosen row stand nearer to the camera, as in every glyph whose `activate` moves its plate [D].
- The seller's line names the driver and the driver's team (`ebay_buy_screen_seller`).
- Selling: the car with its history and the three terms, duration, start price and fixed price. Select asks `ebay_sell_auction_begin_*` (No/Yes) before the auction starts.
- The picture of one's own car is `car_free_race_<car>_user`; a `_bonus` car shows its model's [D: only those names exist]. An offer's is `car_free_race_<livery>`; the grounds are `car_ebay_bg_bg_01` to `_07` [D].
- The same movement of the chosen board now also shows on Driver Offers and Team Mate, as recorded there [O].
- An arrow of a selling row with nothing behind it is pale [O]: it gets `active_disable` on the chosen row and `disable` on another instead of `activate` and `deactivate` (0x495900, asked for both sides by 0x4959F0) [V], and its `Alpha` goes from 0.75 to 0.35 [O]. Both events are a `FEEVENTNEAREST`: of its steps the one whose frame is nearest runs (0x4BA250) [I]; `osd::Step::Nearest`.
- Help stands on button 4 of the buying page (`ebay_buy_help`). The guide says `Ebay_Buy_Help`, cuts short what it was saying, and does not begin the line again while it runs (`IBNonQueueingSpeech`, 0x512920) [V].

## Window and race hand-off

- `grid-app --career` opens the [one-window host](FRONT_END_FLOW.md#5-port-state-machine-authored). GRID World fades out to Loading, then the race uses the same window. Back from the race opens Loading and returns to GRID World rather than Race Day. The host applies the same window preferences as Race Day.
- Code 22 (`CAREER_GO`) signals that `<data dir>/career-race.ini` is ready. Both host and process runner pass that file, `--from-menu` and `--career-result <data dir>/career-race.result` to the race, after clearing the previous result. The race writes the result at the start of its fade (`Fade::next() == Code(21)`); the rebuilt career screen collects it and selects the next event page or rewards.
- `GRID_FRONT_END=processes` retains the F771 supervisor for diagnostics. Its shared `transition::run_supervised` hand-off keeps the leaving window black with “Loading” until the next process opens in the same position; `--career-screen` still runs that standalone screen.
- Sounds (F772/F788's shared rules, `hud_sound`): `install_front_end` plays the screen whooshes and the loading sounds at the Effects Volume. `update` plays the widget cues through the same sink (`hud_sound::menu_cue`): a cursor move is `UDLR_move`, a row that cycles a value (region, fee, livery part) is `item_discrete`, every other row is `select`, and Back is `back`. Skip Le Mans 24hr (`confirm_reject_lemans`) and the sponsor Remove confirm (`s_d_clear_confirm`), both `ScreenYesNo`, play `overlay_on` when it opens and `overlay_off` when Yes or No closes it, after the press's own cue (`overlay_cue`). Mouse clicks and `GRID_CAREER_AUTO` play the key cues (F772 [I]). The team-name keyboard (ScreenSDU, own enter 0x4A5930) plays no popup sound: its sounds are not traced. Test `steps_queue_the_widget_and_popup_sounds`.
- The overlay's letterbox bars (`transition::borders`, SCREEN_FLOW §1.4) cover the screen as on the event menu and slide off before "Loading".
- The `--career` entry is desktop only. The player start without flags opens the same host at the main menu (zone 1); `--career` and the player start both open there and enter GRID World on its career link (FRONT_END_FLOW.md "Main menu"). The main menu asks the update question once per run in `ask` mode (`Page::UpdateAsk`, the same No/Yes popup as the saved-event question; docs/UPDATES.md).
- Log lines: `drive_career version=1 event=new_career|open|page|entered|offer_taken|go|race_result|race_added|paid|offer_paid|bought|sold|refused|abandoned|quit`; `event=page page=NAME` names each page change (`regions`, `events:Europe`, `details:3`, `cars:3`, `driveroffers`, `offerdetails:0`, `rewards:1/4`, …).

## Expected first-play figures (bmw_si_tour, CAREER_RESEARCH.md §3)

`bmw_si_tour` (event 7, europe_rookie, Touring_Car) [D]:
- cars: the BMW 320si only (`event_vehicle` 9, 55, 58: `bmw`);
- pool: the four Nürburgring layouts. The draw gives `nurburgring_spr` (route_1, 3 laps, order 1) and `nurburgring_gp_r` (route_2, 2 laps, order 2);
- grid (14, 2) on 12 cars: slot 12, the back of the grid.

| Championship place | Prize Money | Base reputation (§3.2) | Reputation paid, default aids at Normal |
|---|---|---|---|
| 1st | 30,000 | 20,000 | 18,000 |
| 2nd | 25,500 | 16,000 | 14,400 |
| 5th | 18,000 | 6,800 | 6,120 |
| 10th | 9,000 | 2,400 | 2,160 |

A win also pays the rookie Team Win Bonus of 20,000 (§3.1), because each AI car is its own team, so the player's team leads. A won event therefore credits 50,000. With all aids off and the manual gearbox, F = 0.2 − 0.1 = 0.1, so a win gives 22,000 reputation. A repeat of the event pays half the reputation of the previous base (pot depletion, §3.2).

## Checks

- [V] Unit tests in `career_screen::tests`:
  - the result and event files round-trip, and a result without the player is rejected;
  - the race profile parses to a 12-car race of the event's cars;
  - digit grouping;
  - ignored, on the purchased data: bmw_si_tour is offered with the BMW; its plan is route_1 × 3 laps and route_2 × 2 laps from slot 12; wins, 2nd places and aids-off wins pay as above.
- The in-app run of bmw_si_tour is recorded in PROJECT_LOG F424.
- Unattended runs: diagnostics `results_continue = SECONDS` (or `GRID_RESULTS_CONTINUE`) makes a scripted run (`--drive-ticks` with `autopilot`) select Continue on the stats and results screens after that many seconds. A career race then runs and returns its result with no input.
- Interactive loop smoke (F771): `tools/career_loop_smoke.ps1` runs grid-app without flags (`-Entry menu`, the player start; `-Entry career` runs `--career`) on a fresh career, picks GRID World on the main menu (`event=main_menu link=career`) with `GRID_CAREER_AUTO=offer` and checks, in order: open, fade in, Driver Offers, offer details, offer taken, fade out with code 22, hand-off, race shows and fades in, hand-off back with 21, career shows, race added, offer paid, rewards fade in, quit, Close, exit 0. `-PagesOnly` runs the screen alone (for window shots of the pages before the race), `-Shots` passes `GRID_WINDOW_SHOTS`. `-Season` runs the screen alone on a seeded season (`GRID_CAREER_SEED=season`: team founded, four events counted, Le Mans pending) with `GRID_CAREER_AUTO=season`, which names the team, opens Team Branding and changes the pattern, skips Le Mans, ends the season and quits.
- `tools/career_loop_smoke.ps1 -OwnEvent` walks an event of the own team the same way: Race Events, event 7, a car bought, both races on autopilot, the standings, sponsors, Reputation Earned and Race Licence on the loading screen, the bank, GRID World, quit. It writes its own small `career.save` and runs two cases, `finish` and `licence` (one point short of the Pro licence of Europe); `-AtOnce` runs them side by side. One verdict line at the end covers both.
- Fully unattended career: `GRID_CAREER_AUTO=EVENT_ID` (or `o` and a driver offer id, e.g. `o15`, or `offer` for the first driver offer on show) with `GRID_AUTOPILOT=1` and `GRID_RESULTS_CONTINUE=3`, then `grid-app --career`. Each screen page acts by itself after 3 s, walking the page tree as a player would (GRID World → Race Events → the region → event details → Select Car → an owned car, else Buy New of the cheapest affordable one; or GRID World → Driver Offers → offer details → Accept): it enters the event, starts each next race, pages through the rewards, returns to GRID World and quits. The supervisor runs the races with `--drive-ticks 36000` (50000 for the Le Mans 24 Hours, whose 720 s limit outlasts 576 s; grid-app now allows up to 72000), so the autopilot drives. No keyboard or mouse input reaches the desktop. Driving is unchanged; it acts only on the post-race screens of scripted runs.

## Not done

- Test offers cannot run unattended: the scripted autopilot exists only in races with opponents. The sponsors' logo variants and logos on the car, the leaderboard speech's audio (the line is chosen and logged), and the original's career look (3D garage backdrop, tiles, car turntable, the bar shutters of the transitions).
