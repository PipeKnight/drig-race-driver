# Cut and unused content in Race Driver: GRID (2008)

What the owner's installation of Race Driver: GRID (Steam, patch 1.3) holds that the game never shows, plays or offers: the first step of [row 138](FIDELITY_BACKLOG.md). Files and the exe were read on 27 December 2026. Nothing was changed in the installation, the game was not started, and nothing is restored yet.

Marks: **[O]** seen in the files, the database or the exe; **[I]** interpretation. "Unused" always names the search behind it (section 1). **Owner, 27 December 2026:** everything here is to be restored, starting with the Porsche. The order is in the backlog rows.

Speech is paraphrased; no original text, sound or picture is stored in this repository.

**Added the same day:** the downloadable packs hold the models of the two Ferraris and the V8 Supercars ([DLC_PACKS.md](DLC_PACKS.md)). The verdicts below are about the installation without them.

## Summary, most worth restoring first

"State" says how much of the thing is there: *complete*, *usable with work*, *fragment*, *name only*. "DiRT" means that the find probably came with the engine from Colin McRae: DiRT (2007).

| # | Find | State | DiRT | What it needs | What the player gets | Row |
|---:|---|---|---|---|---|---|
| 1 | **Restored (F1955).** Porsche 911 GT3, drivable only through four driver offers and the two Le Mans disciplines of Race Day (3.1) | complete | no | a menu entry in the extras mode | the car in GT2 in Race Day and in the own team | row 828 |
| 2 | About 200 recorded engineer lines that no event plays (5.1) | complete | some derby lines perhaps | a message and a condition for each line | a livelier engineer: lost wings and windscreen, encouragement, derby exits, advice after a bad race | row 829 |
| 3 | Saving a replay, with a Replay Theatre (6.1) | done as an extra; the original has button, icon, key and texts, no function | texts perhaps | our own replay file and a list | save a race and watch it later | row 830 |
| 4 | **Restored (F2121).** A prize for each of the ten head-to-heads: the rival's car, or money (4.1) | complete as data | no | reading the table; an extras option, since it changes the career's balance | win the champion's car | row 831 |
| 5 | Two garage lines about the player's earlier off-road racing, and a sponsor that comes with it (5.2) | speech complete; the rule is missing | link to a DiRT save | an own condition and a sponsor offer | an extra sponsor at the start of a career | row 832 |
| 6 | **Restored with the port of the music.** The switch for race music (6.2) | complete: all three modes and the signal for a key event work in the exe; only the menu entry was hidden | no | – | music in every race, or none | row 833 |
| 7 | **Playable with the Prestige Pack (F1955).** Ferrari F430 GT2 and Ferrari 550 GT1 (3.2) | sounds, set-up, statistics and livery rows complete; no models | no | a model, an interior and tuning by somebody else | two GT cars with their own original sound | row 834 |
| 8 | **Restored (F2131).** Slow-motion replay of the final crash (6.3) | complete; it had no way to reach it | no | a link from the wreck menu | the crash in slow motion with its own picture effect | row 835 |
| 9 | **Restored (F2122).** Regional points systems (4.2) | complete as data | no | an extras option | Rookie to class A events score differently, as real series do | row 836 |
| 10 | Teams, drivers and sponsors that never appear (4.3) | complete as data; pictures partly | no | the wider driver roster of the extras mode | bigger and more varied fields | row 837 |
| 11 | Repair of damage part by part, with times (4.4) | data and its reader; no screens | likely | a new garage rule | repair time or cost between races | row 838 |
| 12 | Trophy Room and Unlocked Videos (6.4) | texts only | videos: yes | our own screens; the films from row 741 | a page of trophies, films to watch again | row 839 |
| 13 | A rescue helicopter flying over a track (7.2) | sound and loader; no model or path | perhaps | our own model and path | a moving helicopter at big circuits | row 840 |
| 14 | **Restored (F2122).** Five routes that the career never uses (3.3) | complete | no | event track pools in the extras mode | more Haruna and Long Beach in the career | row 841 |
| 15 | Sounds of the replay buttons (5.3) | complete | no | playing the samples by name | a click and a whir for rewind and pause | row 842 |
| 16 | Corner speed light and rival arrows (6.5) | texts only | yes | design from zero | two more HUD helpers | row 843 |
| 17 | **The reward is restored (F2122).** A reputation reward for realistic damage, and Surface Assist (6.6) | menu text and stored settings; no effect | Surface Assist: yes | one rule for the reward | the reward that the menu promises | row 844 |
| - | Rain (7.1) | code, no data | yes | own effects and grip | wet races | row 136 |
| - | V8 pack slot (3.4) | name only | no | cars of another platform | - | row 137 |

Not worth a row, with the reason: section 8.

## 1. How it was searched

[`tools/cut_content.py`](../tools/cut_content.py) writes the whole installation as text into an ignored folder in about 12 seconds: 78 database tables, all language tables, 1,701 XML documents (front end states and flow, speech events and conditions included), the names of 22,375 files, 27,163 archive entries and all sound samples, and the strings of the unpacked exe.

```
py -I tools/cut_content.py dump "<GRID folder>" local/cut --exe <unpacked grid.exe>
py -I tools/cut_content.py check local/cut
```

An item counts as unused only when all of these stay empty:

1. No database row refers to its id, and no other table holds its name.
2. No XML document names it.
3. The exe holds neither the name nor a pattern (`%s`, `%d`) that could build it. For example the text search first removed 69 texts that match a pattern of the exe, and the music, replay and grid-highlight names, which are built from a number.
4. For database tables and columns: the name is missing in the exe. The game finds both by name, so a missing name means that nothing reads them.
5. For front end states: no node of `system/flow.bin` leads to them.

Limits:

- An index can hide a use. Names that differ only by a number from used ones (gear samples 07 and 08) are therefore left out.
- Speech was read by an offline speech recogniser. It works for the clean garage lines and fails for the radio lines of the race (300–3500 Hz). Whisper large-v3 reads those too ([EXTRA_SPEECH.md](EXTRA_SPEECH.md) section 1).
- DiRT itself is no longer installed on the PC. "DiRT leftover" rests on names and dates inside the files, not on a comparison.
- "No reader" of a string was checked by its references in the exe, not by running the game.

## 2. Community claims from row 138

| Claim | Verdict | Evidence |
|---|---|---|
| The Porsche 911 GT3 is reachable only by contract | **Confirmed for the career, wrong for Race Day** | `vehicle` 21 has `purchasable` 0 and price 0; driver offers 15, 19, 96 and 97 lend it. Race Day offers it in the Le Mans Series and Le Mans 24 Hours |
| Unused speech offers extra sponsors for earlier off-road racing | **Confirmed** | `00_garage/dirtsave_check` and `dirtsave_sponsor`, in all five languages; no XML and no exe string names them (5.2) |
| Unused speech about Ferrari | **Confirmed** | `01_grd_highlights/driverofferintro_9`, a file without a definition, puts the player behind the wheel of a Ferrari, in all five languages (automatic transcripts). The 17 unused "key team driver" lines name no team and no car |
| Unused speech about a "Scooteria" team | **Confirmed: Scuderia Ecosse** | `08_accidents/LeMansTerm_3` and `_4` say that this team is out, and no message plays them. The March 2008 preview still shows the name; the final game shows "Scuderia Lombardo" for `Scuderia_Ecosse`. [I] The lines fell silent because the team was renamed |
| Damage is a pre-race choice with a reputation bonus | **Partly confirmed** | The option's help text promises extra reputation. The value is loaded and never read, so nothing is paid (6.6) |
| Separate switches for race and menu music | **Partly confirmed** | Texts "Race Music": Off, On, Key Events Only, and a registered code class; every Sound Setup has the entry, hidden (6.2). For the menu there is only a volume slider; no text for a separate switch exists |
| Car set-up save and load | **Confirmed as a fragment** | Texts and a save type `carsetup` in the exe; no front end state uses it (6.7) |
| Rally surface grips | **Confirmed as a leftover** | `tyreGrip.csv` has wet, gravel, mud and dirt columns, all 100; the sound banks hold gravel, grass and cobble samples |
| A file with repair timings; a cut repair mechanic | **Confirmed** | `frontend/persistentdataupdate.xml`, `damage_repair` (4.4) |
| V8 Supercars Pack | **Name only on this install** | Patch 1.3 has a third DLC slot with the comment "V8 pack" and a "V8 Pack Readme" text; no V8 file (3.4) |
| Unused car models | **Not found** | Every model folder has a car that somebody drives. The two unused cars have no model |
| Rain | **Confirmed as code** | 7.1 |
| A mod opens the Porsche, Freestyle D, the Detroit derby routes and two touge routes | **Consistent with the original data** | All of them are in the files, and the pools limit them: the derby has two routes, Midnight Touge five, Pro Touge four, Freestyle Drift four Yokohama routes. What the mod itself does was not checked |

## 3. Cars and tracks

### 3.1 Porsche 911 GT3

- [O] `vehicle` 21, `file_string` 911, class GT2. Model, interior, tuning, sounds and six liveries are complete.
- [O] In the career only driver offers use it: 15 and 19 for event 31 (Le Mans Series GT2), 96 and 97 for event 13 (24 Hours, GT2). It cannot be bought, and no own-team event can enter it.
- [O] The Race Day pools let it start in the Le Mans Series and the 24 Hours; GT2 in Race Day leaves it out.
- [O] The unused pool `gt2_fer_por` lists six tracks: Spa, Nürburgring, Jarama, Istanbul, Donington and Le Mans. Its name is not in the exe.
- [I] The pool's name and tracks suggest that the licence limited Ferrari and Porsche to real circuits. If so, the open handling was a legal matter and not a missing piece.
- Restored (F1955): with "Extra content" on "Packs and cut content" (the default on computers) it is on sale and races in Race Day GT2 and in the career's two GT2 events. The price is the mean of the other two GT2 cars. How it works: [DLC_PACKS.md](DLC_PACKS.md) section 4.

### 3.2 Two Ferraris

- [O] `vehicle` 23 (`430`, class GT2) and 28 (`550`, class GT1). Their manufacturer rows, 14 and 18, are named "removed", and the model names are the placeholders "four" and "five".
- [O] What exists for both: engine and mechanical sound banks (`audio/eng_430`, `mec_430`, `eng_550`, `mec_550`), `engine.ini` and `gear.ini`, a `carsetup.bin` entry, AI braking statistics, an interior row and four livery rows each. Eight texts without a user name the liveries after real teams of 2006, among them Scuderia Ecosse and Larbre.
- [O] What is missing: the folders `cars/430` and `cars/550`, interiors, thumbnails and the tuning files.
- [O] No event, offer, opponent or Race Day row uses them. Only `network_team_vehicle_livery` does, a table that the exe does not name.
- [O] The Ferrari F430 GT2 and 550 Maranello GT1: a preview build of March 2008 still names them (section 9). [I] Removed late because of the licence.
- [O] The Prestige Pack later sold both cars, as "F430 GTC" and "575 GTC". Its rows have new ids, but use the interior rows 26 and 31 of the base game, and it relies on the sounds that the base game holds. So nothing has to be made: the pack's folders complete these cars.

### 3.3 Tracks

- [O] All 97 route folders have a database row, and each is in at least one Race Day pool: **no finished route is hidden**.
- [O] Five routes never appear in a career event: Haruna `Route_1`, `Route_2`, `Route_3` and `Route_8`, and Long Beach `Route_5`.
- With **Extra content** (F2122) each joins the events of its closest sibling: a layout of the same track in the same Race Day pools, the nearest in length. The three Haruna night routes join Midnight Touge (event 10), the day route the Pro Touge events 40 and 45, and the reversed short Long Beach the eBay Muscle Cup (22). An event's first run stays the original's; a new route comes up when the event is entered again. Its reference time is Race Day's. AUTHORED rule.
- [O] Tracks that exist only as names: Fuji (`track` 52, with texts for a Grand Prix and a drift layout), `test_track`, and "Test weather". Three more route names have no route: a fourth reversed Yokohama loop and a "Master Touge Run" at Haruna in both directions. A second search through the database, the texts of the three packs, the exe, the speech lists and all file names (2026-12-27) found one more name only: "Mt Panorama Reverse" in the third pack ([DLC_PACKS.md](DLC_PACKS.md) section 1.2).
- [O] Le Mans, Shibuya and Washington have an extra `track.jpk` one level above their routes. The exe builds the path from country, track and route, so these files are not loaded [I: older builds].

### 3.4 Downloadable packs

- [O] `frontend/fe_DLC_data.xml` and `system/dlc_data.xml` of patch 1.3 name three packs in comments: car pack 1, car pack 2 and V8 pack. The DLC texts have a readme title for the 8 Ball, Prestige and V8 packs.
- [O] The installation has no car, track or sound of any of them.
- The packs themselves are row 137.

### 3.5 Promo cars and other single finds

- [O] Five cars in special paint (`vehicle` 52–55 and 58) are complete and open only with a bonus code: [BONUS_CODES.md](BONUS_CODES.md), rows 530, 558 and 559.
- [O] `vehicle` 51, "SkipFE", with 17 rows of test liveries without files: a shortcut of the developers.
- [O] `cars/vip/vie.csv` is an older tuning file of the Viper (version 2.1; the car uses `vip.csv`, version 3). Nothing names it.
- [O] 13 driver-offer pictures belong to no offer: `spk_00`, `spk_02`, `dbr_00`, `esp_00`, `sky_05`, `lac_01`, `lac_06`, `c5r_00`, `ccx_hero`, `gtr_00`, `cam_02`, `dbr_hero`, `c6r_00`. [I] The set of offers changed during development.

## 4. Database

Eleven tables have names that the exe does not hold: `career_license`, `driver_preferred_format`, `grid_order`, `head_to_head_rewards`, `network_team_vehicle_livery`, `separator`, `surface_type` (empty), `team_mate`, `team_vehicle_model`, `vehicle_light_colours` and `vehicle_unlock` (empty). The same is true of these columns: `event.money_string_id`, `percentage_towards_completion`, `player_livery_number` and `teammate_livery_number`; `event_track_pool.net_laps_long`, `_med`, `_short` and `net_timed`; `livery_price` and `livery_tint_1` to `_3`; `network_tier_event.network_tier_id`; `vehicle_interior.sequential_type`.

[I] Three plans show through: a fixed cast of 35 team mates with a fee and a share of the winnings (the game hires from 345 drivers instead), online laps per event, and liveries with a price.

### 4.1 Head-to-head prizes

- [O] `head_to_head_rewards` has one row for each of the ten head-to-heads: a car and an alternative sum.

| Event | Car | Alternative sum | Event | Car | Alternative sum |
|---:|---|---:|---:|---|---:|
| 69 | `tch` | 500,000 | 79 | `df3` | 5,000,000 |
| 70 | `bmw` | 1,000,000 | 75 | `350` | 500,000 |
| 71 | `dbr` | 5,000,000 | 76 | `s15` | 1,000,000 |
| 72 | `bos` | 500,000 | 77 | `787` | 5,000,000 |
| 73 | `vip` | 1,000,000 | 78 | `ccx` | 20,000,000 |

- [O] Each of the ten cars has a `livery_hero` folder, the paint of the champion.
- [I] The winner was meant to get the champion's car, or money instead, perhaps when the car was already owned. The sums are stored amounts; the screen converts them ([F1921](../log/F1921.md)).
- Restored with **Extra content** (F2121): the first win over a rival gives the car. A team that has the model gets the sum on top of the prize money (AUTHORED). That is the usual case: eight events admit only the model that they give. Only 71 (raced in a `df3`) and 79 (raced in a `dbr`) hand over a car; [I] their two rows look swapped in the table. The garage then shows the original's scene of a car won with the engineer's line, which the original never reaches ([GARAGE_WORLD.md](GARAGE_WORLD.md) "Presentations"). The event's details name the car or the sum. Off, a win pays as in the original.

### 4.2 Points

- [O] All 71 events use points table 6. Eight others exist, for example a rookie table (10, 8, 7 ... 1), European class B (12, 10, 8 ...) and class A (16, 12, 10 ...), American and Japanese ones.
- [O] The formats `endurance` and `head_to_head` of `competition_format` belong to no event.
- Restored with **Extra content** (F2122). [I] The pairing is read from the names, no code or data proves it:

| Region | Rookie | Pro | Expert |
|---|---|---|---|
| Europe | `eur_rookie` 10, 8, 7 ... (9 places) | `eur_class_B` 12, 10, 8 ... (9) | `eur_class_A` 16, 12, 10 ... (9) |
| America | `US_Rookie` 20, 18, 16 ... (12), the original's for every event | `US_ARL_National` 120, 110, 100 ... (12) | `US_ARL_Pro` 160, 140, 120 ... (12) |
| Japan | `Japan_GT_J2` 30, 22, 17 ... (11) | `Japan_GT_J2` | `Japan_GT_J1` 50, 45, 42 ... (9) |

- Japanese drift events use `Japan_Drift` 9, 7, 6 ... (8 places). AUTHORED: Japan has two GT tables for three ranks, so its rookies share the lower one. International and Le Mans events keep the original's table. The points decide an event of several races and the team's win; money and reputation follow the places as before.

### 4.3 Entrants nobody meets

- [O] 19 teams without a driver, 67 drivers who enter no event (many are real endurance drivers of that time), and about 142 of 541 recorded driver surnames that fit no driver row.
- [O] Sponsors without an offer, among them No Fear, Interspares, Motul, Pramac, TVR, Rolex and Michelin; three sponsor packs and one logo without a sponsor.
- To restore: they fit the wider Race Day roster that row 138 already plans.

### 4.4 Damage repair

- [O] `frontend/persistentdataupdate.xml` has a `damage_repair` section for ten parts: cleaning, engine, gearbox, driveshaft, exhaust, bodywork, cooling, suspension, wheels and turbo. Each has times for a heavy and a light state (5 to 20 units), and most get cheaper when cleaned together. Extra rules cover the exhaust: a minimum legal state of 40 %, and bodywork that has to be whole before the exhaust can be repaired. Five colour steps for a damage icon follow.
- [O] The exe has readers for the section (strings 0xCB8FC0 and 0xCB9030, used at 0x4770C2–0x4772A5), but no text and no front end state mentions a repair.
- [I] The service area of DiRT's rallies: a limited time to repair parts between stages.
- [O] The same file has five gear-ratio steps for a car set-up (0.8 to 1.2), also without a screen.
- [O] The **car wash** next to it is not cut. The pages `view_vehicle_buttons` and `view_vehicle_buttons_nosale` of the player's cars have a Wash pill that leads through `wash_vehicle_confirm` to `wash_vehicle` (`StateWashVehicle`). This is the sender that row 144 was missing.

## 5. Speech and sound

### 5.1 Lines that nothing plays

`speech` defines 907 lines and the event file 1,154 messages. Three groups never sound:

| Group | Files (one language) | Content by name |
|---|---|---|
| Defined, but no message asks for them | 40 defined lines with 70 takes | lost right wing, bumper and windscreen; sponsor's damage limit; gaps for 2nd and 4th; encouragement; "top three is still possible"; places changed by penalties; drift flag, zone and off-line; derby cars out, and hitting the barrier; headlights at Le Mans; a crash in the intro |
| 14 driver-offer introductions without an offer | 7, 10, 16, 21, 23, 25, 29, 32, 35–40, plus files 9 and 41–43 without a definition | [I] offers removed together with the pictures of 3.5 |
| Files without a definition | 157, without the driver names | lost wheel, light tyre damage, team lap record, spare drivers, 14 Le Mans retirements, 10 derby openings, rolls onto the roof, two cars meeting on the derby's crossing, great drifts, 17 "key team driver" lines, replies for an online host (countdown 30, 20 and 10, kick votes), 14 lines of the demo |

- [O] `End_Event_Retired_Hard` (three takes) advises an easier level after a retirement. `Le_Mans_Win`, `win_man_1` to `4` praise a win. `Starting_Team_name_chosen_random` jokes about a random team name. `Driver_Offers` explains what offers are good for.
- [O] The line after the international final, `Reward_Head_To_Head_Won_Final`, is recorded, and the exe asks for it, but the event file has no message for it: silent in the original too (DISCIPLINES.md section 7).
- [O] `Reward_Head_To_Head_Won` is spoken only over the scene of a car won, and no head-to-head gives a car: the original never says it (row 883, [GARAGE_WORLD.md](GARAGE_WORLD.md) "Presentations"). With extra content on, the scene and the line come with the car (4.1).
- [O] Some conditions that look usable never come true: [SPEECH_CAREER_PARAMETERS.md](SPEECH_CAREER_PARAMETERS.md) lists them.
- Restored with "Extra content" on "Packs and cut content": [EXTRA_SPEECH.md](EXTRA_SPEECH.md) has what the lines say, where each plays and which are left out.
- [R] The 17 "key team driver" lines warn of a strong rival at the start; they name no team. The "Scooteria" of row 138 is Scuderia Ecosse, in a Le Mans retirement line.

### 5.2 The off-road past

- [O] `dirtsave_check`: the engineer has heard that the driver raced off-road before and says it is now about the track. `dirtsave_sponsor`: because of that experience the engineer found one more sponsor, who pays well. Both are clean recordings in five languages.
- [O] The exe has no string "dirtsave", and no document names the files.
- [I] The file names say what triggered it: a save file of Colin McRae: DiRT on the same machine. The whole check was removed; only the voice is left.
- To restore: any condition will do in the extras mode, for example a choice when the profile is made. The sponsor needs one offer row of our own.
- **Port (row 832), with `[game] extra_content = on` only.** Before the first race the game asks whether the player raced off-road before. After a Yes the engineer speaks of it on the first page after that race. The extra sponsor comes with the first sponsors an event brings, on the original's page for new offers, and the second line follows in GRID World. The question, its moment and the offer are AUTHORED: Interspares, a sponsor in the tables that no event offers and that has a logo for the menus and one for the car, pays what the best offer of the lowest events pays (5,250) for their easiest place (fifth or better). A career begun before is not asked. A sponsor once received stays when extra content is switched off.

### 5.3 Samples

- [O] `env_swooshzing`: 36 of 78 samples are named by no table. The code takes 14 of them by number for its replay buttons (rewind, fast forward, pause, slow), so those are not cut ([REPLAY.md](REPLAY.md) §2.7); unused are among others `rep_fast_ff`, `rep_fast_rew`, `rep_slow_ff`, `rep_slow_rew`, `rep_rwd_clk` and `rissit`. The swoosh system itself never runs in the original ([AUDIO_RESEARCH.md](AUDIO_RESEARCH.md)).
- [O] `env_trackprops`: 59 of 300 without a user: benches, bushes, small trees, brick walls, a fence, tape, a helicopter engine.
- [O] Also: airbrake and a reversing signal, cobble, gravel and grass surfaces, a `debug` bank with a cannon, a tone and a test tune, and a European siren in Milan.
- [O] Every race and replay song is named by the code. One menu song is not: `femusic3.WIO` (294 s) is missing from `CMSamples.dic` (row 1004). How the race music option works is in 6.2.

## 6. Menus and texts

Of 4,872 texts, 1,022 have no user; 67 of 833 front end states are never reached, most of them fades.

### 6.1 Replay save and Replay Theatre

- [O] Every replay bar has a save button with an icon (`replay_icons_save`) and the action `save`. The action "Replay Save" is bound to the S key. Nothing asks for it ([REPLAY.md](REPLAY.md)). Texts for a "Replay Theatre" with "all your saved replays" have no screen.
- Restored as an extra (row 830): a file of DRIG's own, a list page on Race Day with the original's texts and a limit of 2 GiB ([REPLAY.md](REPLAY.md) section 3.4).

### 6.2 Race music

- [O] "Race Music" with Off, On and Key Events Only. The exe registers `DataRaceMusicToggle` (0xCBF0B0) and reads the option in 0x4A9E80, but no screen contains the switch.
- [O] The exe has three modes for it: 0 is off (0x420DF0), 1 plays only in a race that names its song (0x420E40), 2 picks one of eight songs for every race (0x412980). The page's item `music_toggle` exists in every flow's Sound Setup, written as not visible.
- [O] The finished game runs in mode 1, and the signal for a key event does work (corrected on 30 December 2026: only the setter 0x412930 is without a caller). The career names a song for the race that founds the own team, for every race of a head-to-head and for a race that can earn a licence. All other races have no music. Rules and songs: [MUSIC_RESEARCH.md](MUSIC_RESEARCH.md) section 4.
- So only the switch was cut. DRIG has it as `[sound] race_music`, in the Sound Setup and in PC Settings.

### 6.3 Slow-motion crash replay

- [O] `terminal_damage_replay` and `terminal_damage_slowmo_replay` (the second with `slowmo="true"`), both of the class `StateTerminalDamageReplay`, which also applies its own picture effect. The flow leads to neither; the crash replay of the finished game takes another way ([REPLAY.md](REPLAY.md)).
- Restored (row 835): with "Extra content" on (the default on computers) the wreck menu has a fourth button, Slow Motion. It plays the crash at a tenth of the speed with the state's own picture effect, as its code does ([REPLAY.md](REPLAY.md) §2.5).

### 6.4 Trophy Room, videos

- [O] A button and a title "Trophy Room" for the team's achievements; no state. A page "Unlocked Videos" with a "Champion of Champions" film, a "Career 100% Complete" film and a "DiRT Intro Movie"; no state.

### 6.5 Options without a screen

- [O] Corner Speed Light and Rival Arrows in the HUD options, separate volumes for engine and headset, a page with race positions in the pause menu, damage icons, a screen calibration page that still speaks of the DiRT logo.

- The light itself is not cut: the original shows its excessive-speed light beside the minimap (0x6BA460, [RACE_HUD.md](RACE_HUD.md)), and the port draws it. [I] Corner Speed Light was the switch for it. Rival Arrows has no picture and no rule in the files.
- Corner Speed Light is back on Screen Setup under the game's name (row 843): the light is the original's by default, with the port's lamp in three colours as another value, drawn from zero ([RACE_HUD.md](RACE_HUD.md) section 6.11). Rival Arrows is back beside it, off by default, with arrows of the port's own (section 6.12).

### 6.6 Settings without an effect

- [O] `realisticDamage` and `surfaceAssist` are loaded and never read ([CAREER_RESEARCH.md](CAREER_RESEARCH.md) section 3.2). The help text of Realistic Damage promises more reputation; the reward code does not look at it. The Race Options page has a hidden row for the option ([CAREER_SCREEN.md](CAREER_SCREEN.md)).
- With **Extra content** (F2122) the row is shown before Pro Mode, and a race with it on earns the 5 % of `rewards.xml`. It is on in a new career, as in the original's profile. Off, the player's car takes half the damage from a hit (gain 1 instead of 2, [MECHANICAL_DAMAGE.md](MECHANICAL_DAMAGE.md)). Surface Assist stays without an effect.

### 6.7 Car set-up files

- [O] Texts to save and load a vehicle set-up, and the save type `carsetup` in the exe (0x479C30, 0x4AEC50); no state uses them.

### 6.8 Traces of DiRT and of the builds before release

- [O] The question on leaving the game still names Colin McRae: DiRT in one unused text; session types Rally and Hill Climb; a table of `cmr6db_` names (0xCDF5F4), a co-driver call and pace-note animations in the exe. The race itself runs on classes named `RallyRacing...State`.
- [O] A demo with a time trial and two web challenges ("Euro" and "U.S. eBay"), and a career preview for journalists that calls itself 80 % complete.

## 7. Code that the data never switches on

### 7.1 Rain

- [O] The exe has a weather effect manager with rainfall, drops on the windscreen and wipers (0x966B40, 0x967A60, 0x97E790) and a weather selector class without a screen (`IBComboDatabaseWeather`, 0xCBF5BC). `effects/weather_fx.xml`, dated 22 December 2006, switches all of it off; `rainfall.pssg` and `windscreen_fx.pssg` are missing. The wet column of the tyre grip table is 100 everywhere. [I] From DiRT. See row 136.

### 7.2 Flying and driving scenery

- [O] `audio/animatedObjectEmitters.xml` names a rescue helicopter, `heli_rescu_01`; its loader (0x456C10) also knows planes and ground vehicles. No scene holds such an object ([SOURCE_VEGETATION.md](SOURCE_VEGETATION.md)); the engine sample exists.

## 8. Found, but not worth restoring

| Find | Why not |
|---|---|
| Swoosh and wind sounds | They never run in the original, and the original's sound is the reference |
| Fuji, test track, fourth Yokohama loop, Master Touge | Names without geometry |
| SkipFE car, debug sounds, developer menus, `vie.csv` | Tools and old versions of the developers |
| Online host, vote and ranking texts and lines | DRIG has no online play |
| Demo and preview texts | Belong to builds that are not this game |
| Rally session types, pace notes, `cmr6db_` | DiRT leftovers with nothing behind them |
| Prices and tints of liveries, fixed team mates | Columns without a rule; the finished game has a better one |
| Extra `track.jpk` files | Older versions of data that the routes hold |

## 9. The preview build of 7 March 2008

Every line of this section comes from the Xbox 360 preview disc that the owner supplied. It was read statically and nothing of it is in the repository (policy: F901). Log: F2004.

- [O] The disc is a trimmed preview. Its database (74 tables; the final game has 78) and six language files are complete. Models exist for six tracks only (Jarama, Milan, Shibuya, Yokohama, San Francisco, Washington) and for 19 cars.
- [O] **The Ferraris are confirmed (3.2).** `vehicle` 23 and 28 are still called `430` and `550`, their manufacturer `ferrari`, and the texts say F430 GT and 550 GTS Maranello. Both have two rows in `free_race_restrictions`, the table of Race Day's fields; the final game has none. Their interiors and Race Day pictures are on the disc, their bodies are not.
- [O] Race Day has a discipline `endurance`. The final game has Le Mans, the Le Mans series and the demolition derby instead.
- [O] Six driver offers against 76. The 71 career events have the same names; prizes and reputation differ. Many invented teams and drivers have other names.
- [O] **The speech tables ask for lines that the final game never plays (5.1):** the lost wheel, broken headlights at Le Mans, light tyre wear, the drift flag and its zone, the car on its roof, eliminated in the derby, the 24 hours completed, and more barrier hits and wrecks by name. So these lines have original conditions. `ddEliminated` still names the right folder, and the barrier lines carry the same number as their message.
- [O] The two lines about the off-road past (5.2) are not in the preview's tables either.
- [O] Rain (7.1): the same settings file of December 2006, with everything off. No rain model was found.
- [O] The team `Scuderia_Ecosse` is still shown under its real name. The final game calls it "Scuderia Lombardo".
- [O] **Speech recordings:** 15,467 files in five languages, of which 15,459 can be decoded. By loudness curve and, for the rest, by text they are the lines of the final game, some in another take. 218 of the player's first names were not compared by text. No line was found that the final game lacks.
- [O] Recordings of more than 22,528 bytes, most lines longer than 5 to 6 seconds, are encrypted and stay closed. So a long unknown line of the garage cannot be ruled out, nor can the two lines about the off-road past.
- [O] No V8 car, no Bathurst and no text that offers damage as a choice before a race.
- Not read: the archive's index and the executable, which are encrypted and stay closed. So the files have no names, and unused code was not looked for. Two ranges of the archive, about 27 to 86 MiB and 103 to 532 MiB, look encrypted too; what they hold is unknown.

## 10. Open questions

- Whether the `drift_cam_rear`, `chase_top_down_far`, `boot`, `back_seat` and `lookat_driver` cameras in the camera files can be chosen by any key or replay. Their readers were not traced.
