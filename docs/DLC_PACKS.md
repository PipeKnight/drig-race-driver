# Downloadable packs of Race Driver: GRID (2008)

What the three downloadable packs hold, how the original loads them, what DRIG can already read, and the steps to play them: the study for [row 137](FIDELITY_BACKLOG.md). Read on 27 December 2026 from the owner's own archive, a conversion of the Mac version's files for the PC. Nothing in it was run, and the game's folder was not changed.

Marks: **[O]** seen in the files, the database or the exe; **[D]** read in the disassembly; **[V]** tried with DRIG; **[I]** interpretation.

How to install the packs, in everyday words: [PLAY_WITH_DLC.md](PLAY_WITH_DLC.md).

The files belong to their owners. DRIG never contains, downloads or links to them; it only reads a folder that the player already has.

## Summary

- [O] The packs hold 21 car folders and one track, Mount Panorama at Bathurst. **Every car and the track have all the files that the original's cars and tracks have.**
- [V] DRIG plays the 18 cars of packs 1 and 2 and Bathurst from the player's own folder. That is so by default on computers since F2060 (`[game] extra_content`; section 4). Without a pack, or when it is off, DRIG reads the original game only.
- [O] The third pack, with the two V8 Supercars, was never finished: cars, sounds, texts and AI data are there, but **no database row makes the cars selectable**.
- [O] The two "cut Ferraris" of [CUT_CONTENT.md](CUT_CONTENT.md) are cars of the second pack. The base game holds their sounds, set-up and interior rows, the pack holds the models.

## 1. The packs

### 1.1 Cars

Class and Race Day discipline come from the packs' `vehicle` and `free_race_restrictions` rows.

| Pack | Folder | Car | Race Day |
|---|---|---|---|
| 1, 8 Ball | `s20` | Honda S2000 | Drift Battle, Drift GP, Freestyle Drift |
| 1 | `mf1` | McLaren F1 GTR | GT1 |
| 1 | `evx` | Mitsubishi Lancer Evo X | Pro Tuned, Pro Touge, Midnight Touge |
| 1 | `pfb` | Pontiac Firebird | Pro Muscle |
| 1 | `c30` | Volvo C30 STCC | Touring Cars |
| 1 | `tvr` | TVR Cerbera Speed 12 | Prestige |
| 1 | `vwn` | Volkswagen Nardo | Prestige |
| 1 | `ngt` | Nissan GT-R GT500 | GT1 |
| 2, Prestige | `lot` | Lotus 2-Eleven | GT Club |
| 2 | `lgt` | Lamborghini Gallardo GT | GT2 |
| 2 | `l56` | Lamborghini Gallardo LP560-4 | Prestige |
| 2 | `fur` | Mazda Furai | Prototype |
| 2 | `slr` | Mercedes SLR McLaren 722 | Prestige |
| 2 | `teg` | Honda Integra Type-R | Touring Cars |
| 2 | `bug` | Bugatti Veyron | Prestige |
| 2 | `xkr` | Jaguar XKR GT3 | GT2 |
| 2 | `430` | Ferrari F430 GTC | GT2 |
| 2 | `550` | Ferrari 575 GTC (the folder keeps the name 550) | GT1 |
| 3, V8 | `fbf` | Ford Falcon BF | no rows; V8 Supercars with ours (section 4.1) |
| 3 | `hve` | Holden Commodore VE | the same |
| 2 | `int` | the same Integra again | none, no rows: `teg` is the used one |

- [O] Each car has models in both levels, tuning (`.csv`, `.ned`), damage and shading files, cameras, an interior and at least one team livery plus the player's livery. The Lotus has five liveries, the Nardo two, each V8 car ten.
- [O] Five cars (`430`, `550`, `c30`, `teg`, `xkr`) have no `_boxes.xml`. Two cars of the base game have none either (`rx7`, `tra`).
- [O] No car can be bought: `purchasable` and the prices are 0 in every row. The packs were for Race Day and online play.

### 1.2 Bathurst

- [O] `tracks/australia/bathurst/route_0`, built on 27 February 2009, 6,206 m, 163 progress gates, three timing splits. It has the same set of files as Spa, and AI lines, sounds triggers, replay cameras and a start grid.
- [O] Race Day offers it in nine disciplines with 12 cars each: Touring Cars, GT1, GT2, Prestige, Prototype, Open Wheel, GT Club, Pro Muscle and Pro Tuned.
- [O] The third pack's texts name a second layout, "Mt Panorama Reverse". No route for it exists. The menu files of packs 2 and 3 do hold a second map, `bathurst_1`, beside `bathurst_0`: track, base and start marker have the same places and sizes in both (the marker's own shape was not compared). The reverse layout was begun in the menus, not on the track [I].

### 1.3 Online events

- [O] Pack 1 has 18 events and pack 2 has 16, nine of them at Bathurst, with grids of drivers and cars. They belong to online tiers. [I] They would make good championships in the extras mode, since DRIG has no online play.
- [O] The third pack's texts name three series: V8 Bathurst Challenge, V8 City Jam and V8 Global Tour. No event rows exist.

## 2. What the files are

| File | Content |
|---|---|
| `1.id`, `2.id`, `3.id` | Three short text files with the pack's number |
| `dlc_info/dlc1.xml`, `dlc2.xml` | Pack number and name ("CAR PACK 1", "CAR PACK 2"); none for pack 3 |
| `database/dlc-database-a1`, `a2`, `a3`, `a9.bin` | Extra rows, in the format and with the `schema.bin` of the base database |
| `database/dlc-database-p1` to `p3.bin` | Patches of the base database (section 3) |
| `language/language_*_dlc_1` to `_3.lng` | Extra texts in all languages |
| `ai/*1` to `*3.xml` | Complete copies of the base AI files, with entries added |
| `audio/DLC1` to `DLC3/` | One `CMSamples.dic` with its engine and mechanical banks each |
| `audio/carsetup_1` to `_3.xml` | Sound set-up of the new cars, the text form of `carsetup.bin` |
| `frontend/fe_DLC_1` to `_3.pssg`, `b_DLC_*` | Menu pictures: car renders, logos, track map |
| `tracks/*/*/route_*/ai_vehicle_track1` to `3.xml` | One copy per pack of the braking data of every base route |
| `ghostlaps/grade_*3121.xml` | Ghost laps for Bathurst |

Details that a loader needs:

- [O] New ids start at 2000 for pack 1 and at 3000 for pack 2. None collides with the base game. Some rows point to rows of the base game: the Ferraris use the interior rows 26 and 31 and the Jaguar row 1.
- [O] The rows of one pack are spread over several files. Seven cars of pack 2 are in `a9`. **Bathurst's `track` row is in pack 3's file `a3`**, while its `track_model` row is in `a2`. All files therefore have to be merged together.
- [O] The Ferraris' sound banks are listed in `DLC2/CMSamples.dic`, but the files `eng_430`, `mec_430`, `eng_550` and `mec_550` are only in the base game's `audio/` folder. The Ferraris' set-up is only in the base game's `carsetup.bin`.
- [O] The Jaguar has no engine bank of its own; `carsetup_2.xml` gives it those of the base car `c65`.
- [O] `ai_vehicle_statistics1.xml` adds the eight cars of pack 1, files 2 and 3 add both V8 cars. **Eight cars of pack 2 have no entry of their own in any file**: `lgt`, `l56`, `slr`, `bug`, `fur`, `teg`, `lot` and `xkr`. Every file has a `default` entry, which the original loads for them (section 3).

## 3. How the original loads them

- [D] `StateEnumerateDLC` (0x580670) looks for files that match `*.id` in the game folder and only then goes on; 0x580760 passes the name `win_dlc` to the content system.
- [O] `system/dlc_data.xml` of patch 1.3 lists the databases for packs 0 to 9: first `dlc-database-aN.bin` as "DLCN", then `dlc-database-pN.bin` as "PATCH". `frontend/fe_DLC_data.xml` lists the menu packages of packs 1 to 3 and names the third "V8 pack".
- [O] `audio/DLC%i/` (0x42A3E0) and `audio/carsetup_%i.xml` (0x42A5A0) are built from the pack's number.
- [D] The statistics loader (0x7A2560) walks the `vehicle_type` entries and loads those asked for (0x7A2260). When it found fewer than asked, it loads one more, `default`: 0x7813C0 hands out the name at 0xE4D088, and an initialiser (0xC79E50) writes the text `default` there when the program starts. A car whose row leaves the type empty gets the same name (0x7A5700). So a car without an entry falls back to `default` in the original; that the driver code then reads that entry for the car is [I]. The row of the Ferrari 575 GTC asks for `default` by name [O].
- [O] A patch file starts with `PBDN` and the number 1, followed by records of a length, an offset into `database.bin` and the bytes to write. All records were decoded: they switch cars on and off for online play, exclude two cars from an achievement, repair one voice name, and, in pack 3, take the right to enter Le Mans from vehicle 31. DRIG needs none of them.
- [O] The base installation has pack 0 (`dlc_info/dlc0.xml`, "PATCH DATA"): 13 online event rows and a patch of the same kind.

## 4. How DRIG reads the packs

Put the pack's content (the folders `database`, `cars`, `tracks`, …) into one folder of the [mods folder](MODS.md); the folders that an archive puts around it may stay. The packs also work in the game's folder itself, where the original looks for them, or in a folder of their own there.

**Extra content** in PC Settings > System (`[game] extra_content`) applies when the game is started again:

| Value | Setting | What it offers |
|---|---|---|
| Original game | `off` | the original; no pack file is read. The default on Android |
| Packs only | `packs` | the packs that the player has. Without a pack this is the same as the original game: nothing of the module runs, and the database, the race and the career take the original's path |
| Packs and cut content | `on` | the packs, and what the original holds without offering it ([CUT_CONTENT.md](CUT_CONTENT.md)): the Porsche 911 GT3 and the engineer's unused lines. The default on computers (owner, 29 December 2026) |

The headless race programs, the soak and the identity check never ask for extra content. A tool that starts the game and means the original sets `GRID_EXTRA_CONTENT=off`, which goes before the settings file and also reaches the races that the game starts.

System also lists each pack with its cars and tracks, and has a button that opens the mods folder.

**Damaged packs.** Every car of the original has the same 15 files, every track 19 and every route 17 [O]. A pack's car or track is used only when these are there, no PSSG file is shorter than its own header says, and the car's sound bank holds all its recordings. What fails is left out with its rows, and the page names it. A pack database that cannot be read leaves out that pack.

`grid_tools::extra_content` does the work; no car or track is named in it.

| Part | What it does |
|---|---|
| Database | `read_database` adds the rows of every `dlc-database-aN.bin`, its events, drivers and teams too (section 4.2). A car or route whose folder is missing is left out with its rows, because a series with a missing car would disappear from Race Day |
| Prices, career | AUTHORED: every car of a pack (and with cut content every car of the base game that counts as a model and has its folder) that is not for sale gets the mean price of the cars on sale in its Race Day class, and joins the career events that take most of them and at least two. The packs' own events keep the cars that their rows name. The Porsche 911 GT3 of the base game is such a car: 277,500 to buy, 167,500 to sell, with a place in Race Day GT2 and in the two GT2 events. Of the packs' 18 cars, 14 join career events; the F430, the Gallardo GT, the Jaguar and the Lotus have their places in the packs' own events (section 4.2) |
| Texts, pictures | `language_eng_dlc_N.lng` and the car pictures of `b_DLC_N.pssg` |
| Track maps | the Race Day page takes the maps that the game's own menu file lacks from the `track_library` of `fe_DLC_N.pssg`, whichever track they show |
| Sounds | a car that is not in the base `carsetup.bin` takes its set-up from `carsetup_N.xml`, and a bank that is not in the base list comes from `audio/DLCN/`. The Volvo's bank names one recording `up_exh` instead of `up_ex`; the one recording left over takes the one missing name [I: the original probably leaves it silent]. The Bugatti, the Lotus and the TVR have extra recordings (`dn_mx`, `up_mx`), which stay unused, and are two samples longer than their set-up says |
| AI | a car without an entry in the base statistics takes the pack's, else `default`, as the original (section 3) |
| Tuning | cells after the 360th are dropped when they are empty or 0; any other text there is still refused |
| Trees | triangles that use a vertex whose position is not a number are left out |
| Cameras | a number is read up to the first character that does not belong to it, as the C runtime does: the Lotus has `-1.8280.` in its `cameras.xml` |
| Cars without rows | rows of our own (section 4.1) |
| AI braking data | when no class of a car is in the route's `ai_vehicle_track.xml`, the pack's copy `ai_vehicle_trackN.xml` that lists it is read. Only the class `v8` needs it |
| Saved career | when the setting goes off, the team's extra cars wait in the save (`parked_car` lines) and come back when it is on again |


### 4.1 Rows of our own: the V8 Supercars

Pack 3 has everything for the Ford Falcon BF and the Holden Commodore VE except database rows. `crates/grid-tools/data/extra_rows.tsv` holds rows of our own (AUTHORED); its header explains the form. They are used only when the player's folder holds one of the cars and no other database, such as a mod's, has rows for them. The code names no car, so another car without rows needs only lines in this file.

- Race Day gets the discipline **V8 Supercars** (the pack's own text `db_V8`) with both cars. Its track pool is a copy of the Touring Cars' pool under a new name, with Bathurst first, because the field is drawn from every car whose rows name the same pool.
- The AI class is the pack's `v8`: the packs' copies of the braking data have it for every base route. `ai_vehicle_config.xml` has no such class in any pack, so its `default` values apply [O].
- Each car has ten liveries of 2007 teams. The pack's texts name a team and a driver for each, and these names are painted on the cars. So a field here has a different livery for every car, each with its own driver. The original's fields repeat liveries and take 16 fixed drivers; they are unchanged. When the player takes a livery, its driver leaves the field.
- The names are read from the player's own pack. The drivers' temperaments (`ai_driver`) are handed out in turn from those of the original's Race Day drivers and say nothing about the real people. The suits are the nearest of the original's.
- Checked in full two-lap races against 11 opponents, without a picture, on Bathurst, San Francisco and Milan: all ran to the end. The best lap at Bathurst was 2:05.9 in the Falcon and 2:04.5 in a Touring Cars race with the Lacetti, both with the automatic driver.
- The minimap's brake light: no route has a table of recommended speeds for the class `v8`. The pack does give the class's corner speeds at every brake line of the AI, for each base route. So the light takes the table of the original class whose corner speeds are nearest, times their mean ratio (AUTHORED; `speed_advice::Table::nearest`). On 53 of the 70 routes with V8 braking data that is the classic muscle cars. The rule knows no car or class name; it serves every class that only a pack lists. At Bathurst no car has the light: the pack's `reducedmechanics.jpk` holds only an empty `dummy.rm`.
- No car of their class is on sale, so the file gives a price: 150,000 to buy, 90,000 to sell, between the Touring Cars and GT2. Their career events are the three series of section 4.2.

### 4.2 The online events as championships

GRID World > Race Events lists the packs' events under the regions, one line for each pack: **8 BALL PACK** (18 events), **PRESTIGE PACK** (16, nine of them at Bathurst) and **V8 Supercars** (three series). They are open as soon as the player has a team. DRIG has no online play, so the AI drives them. What the rows do not say follows rules for all of them (AUTHORED):

- **Rewards.** A championship pays money, sponsors and bonuses. It gives no reputation, does not count towards the season and does not enter the leaderboards, so the original's career keeps its course.
- **Prizes.** The packs give nine prizes, and each is that of the career event with the same name [O]. An event without a prize pays as its namesake in the career; without one, it pays for each race the lowest prize for a race in its discipline, to the nearest 500.
- **Fields.** Online, players took the free places, so some events name only three or four AI cars. A circuit event is filled to 12 cars with drivers of other events: first in the event's own models, then in the classes of its discipline, and always in the model with the fewest cars so far. Drift events stay as they are.
- **Names.** For 23 of their 24 drivers the packs give a key and no text [O]. These drivers race under the name of their team.
- **AI level.** The packs' tiers have the rank Rookie [O], and DRIG uses it with the player's difficulty.
- **V8 series.** Pack 3 has only their names. The Bathurst Challenge is one race of five laps, the City Jam three races in cities, and the Global Tour five races that start at Bathurst. Tracks, laps and prizes are ours.
- An unfinished championship ends when the extra content is turned off.
- The pictures for the events in `b_DLC_N.pssg` (`c_event_images_dlc_*`, `event_logo_v8_podium`) are not shown: the career podium has no box for these events, which stand in a list (row 917).

## 5. Steps

The switch and the list of extra cars are shared with the Porsche of row 138.

| Step | Work | Row |
|---|---|---|
| 1, done | One place that finds the packs, merges their database rows and texts, and is off unless the player turns extra content on | row 861 |
| 2, done | Tuning rows with 380 cells | row 862 |
| 3, done | Trees with broken vertices | row 863 |
| 4, done | Sound lists and set-up of the packs | row 864 |
| 5, done | AI braking statistics for the eight cars without an entry of their own | row 865 |
| 6, done | Pack cars and Bathurst in Race Day, in the dealer and in the career, with prices | row 866 |
| 7, done | Menu pictures, logos and the map of Bathurst | row 867 |
| 8, done | Rows of our own for the two V8 cars, with drivers and a discipline | row 868 |
| 9, done | The packs' 34 events, and the three V8 series, as championships | row 869 |

## 6. Other sources, for comparison

- [O] `GRID_Xtra` 2.55 builds on these packs. It keeps `1.id` to `3.id`, adds its own pack 4 and replaces `database.bin` with one where all rows are merged. It makes the two V8 cars selectable with a new vehicle class, sells the pack's cars, and adds cars from other games or made for the mod (`df1`, `pgt`, `sil`, `srt`, `tsu`) and a reversed Bathurst (`bathurst_rv`) with the original's geometry. This confirms that rows are all that the V8 cars lack. Nothing is taken from it: its rows, prices and models are its author's work. Our V8 rows were compared with its rows by table and column only: apart from prices and career places, no column is filled there that ours leave empty except `not_in_free_race`.
- [O] `Broski's Updated GRID` contains the packs' car folders and Bathurst with the same names and sizes, so the owner's archive was not altered [I].

Evidence (private): the unpacked archive, its decoded tables and the pictures in `local/dlc` of the session's worktree.

## A track of one's own as a pack

Recorded 31 December 2026. `grid-track-pack` (crates/grid-probes) makes a mod folder that offers a copy of an installed route under a new folder name and title. It is the test bed for custom circuits: the copy's files can then be replaced one by one.

```powershell
grid-track-pack GAME_ROOT tracks/europe/donington/route_0 donington_test "Donington Test" 8 local/mods/donington-test --merged
```

- **Rows.** `database/dlc-database-aN.bin` gets a `track` row, a `track_model` row and one `free_race_track_pool` row for each pool that holds the source route, with ids from 7000 + 100 × the pack number. `database::write` and `language::write` encode the files. The pack number is 4 to 9; two packs with one number shadow each other.
- **`--merged`** adds a whole `database.bin` and whole language files with the same rows. DRIG v0.1.4 reads no packs, but its Race Day takes every circuit of the database. Such a mod conflicts with others that replace these files. A version that reads packs skips rows whose ids are there already.
- **Observed** with the v0.1.4 Windows player build: `--list-tracks` offers the route in ten disciplines, and `--track` starts the race with the copied files. The pack path of later versions was not run. The language files have an empty id hash table, so the original game would not find these texts.
- The copied files are the game's own. The folder stays private and is never shared.
- **v0.1.5** reads the pack without `--merged`: `shadowed=0`, the route is offered in the same ten disciplines and loads.
- **`--files DIR`** takes the track's files from a converted track instead of the route, which then only supplies the rows. [AUTOSPORT_TRACK_IMPORT.md](AUTOSPORT_TRACK_IMPORT.md) uses it.
