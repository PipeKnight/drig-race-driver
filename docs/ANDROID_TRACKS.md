# More tracks, events and cars on Android

Plan and state of bringing the rest of Race Day to phones. How the import works in general: [ANDROID.md](ANDROID.md) "Importing the game data". Frame rate: [ANDROID_PLAN.md](ANDROID_PLAN.md).

## 1. Why a phone offered three choices

Only the import list. Race Day builds its choices from the player's files: a track, car or event is offered when its folders are there (`event_menu.rs`, `Catalog::build`). The import copied one fixed list, `import.txt`, made from two traced races: Donington with the Lacetti and Washington route 0 with the Viper. Everything else follows from that:

- a race and a time trial at Donington, and the Viper race, are what those files allow;
- a series such as Touring Cars is left out because its field draws from all its cars, and the BMW was missing;
- textures, loading and the menu have no limit per track. Phones without BC textures convert each track's textures on its first start, as they do for Donington.

Memory and frame rate do differ between tracks; section 3 has the figures.

## 2. How it works now

**The list.** `grid-app --phone-content` writes `android/app/src/main/assets/grid-import/content.txt` from an installation: every track, car and event of Race Day, and for each file its size, its SHA-256 and what needs it. It holds names and checksums, no contents. No track or car is named in the code. The rules (`crates/grid-app/src/phone_content.rs`):

| Item | Files |
|---|---|
| Track | its folder with all routes; the crowd that its `organism_track_dataset.xml` lists; the sound bank of its ambience (`track_model.local_audio_ambience`, looked up in `autoplaybanks.bin`); with a road or a drift area among its routes, also what the format needs that a Custom Race runs as there: the rules, the lines and, on a road, the traffic of a Midnight Touge, or the rules and lines of Freestyle |
| Car | `cars/<car>`, `interiors/<car>`, the engine files and sound banks that its `audio/carsetup.bin` row names, the driver's clips for its `vehicle_interior` row, and the fonts of its cockpit's displays |
| Event | the rules file of its format, the lines that only its format speaks, the traffic of a Midnight Touge, and the team's design where the menu has no other livery for one of its cars; it brings all cars of its field |

Custom Race runs any car on any layout ([EVENT_MENU.md](EVENT_MENU.md)), so no track needs an event. A phone offers a road or a drift area only when those extra files are there; a track copied before that rule lacks them.

`objectmips.nfs` stays behind: the original streams larger prop textures from it, and no reader of the port opens it. That saves 81 MB at Milan. Two files of each cockpit stay behind too, `int_*_anim.xml` and `int_*_environmentmap.pssg`: no reader opens them, and with them the cars of the base import looked incomplete.

`import.txt` stays the base list that every import copies, so phones with a finished import have nothing to copy again.

**The choice.** The import's start screen has **Add tracks and events**, and Race Day on a phone ends with **More Tracks and Events**. Both open a list with the size each choice still has to copy. An event without a place names its tracks ("Demolition Derby needs one of its tracks: Detroit"), and a track where none of the cars could race would name its events. A file that came another way, such as over a cable, counts as present when its size is right. The copy checks every file as the base import does, and an interrupted one offers to continue. **Play without them** removes what was copied of the unfinished choices, because the menu offers a track as soon as its folder is there. Adding from Race Day ends the game and starts it again, since the menu reads the files once.

The player's GRID folder must still be on the phone for that. The start screen now says so.

**By USB.** `tools/push_android_data.ps1 -Also track:europe/milan,event:touring` copies the same files for development.

**Checks.**

- `phone_content` tests, against the installation: the committed list is current; for every event at each of its tracks, a phone with the base list and just that choice is offered every route the full game offers there.
- `tests/phone_import_list.rs`: a game file that the sources name is on one of the lists, now for every car.
- `ContentListTest` (Java): sizes, hints, shared files, giving up an unfinished copy; with the real lists, no track where a car of the base import can race asks for an event.
- `tools/phone_track_survey.py`: runs events with the phone preset on a Linux PC. `--files` lists each file the game opened, and `tools/phone_content_check.py` compares that with what the import would copy. `--phone` runs each event on a folder that holds nothing else. Ten Custom Race starts at Yokohama, Haruna, Okutama, Detroit and Washington, roads and a drift area among them, passed both ways. Without them it measures memory and frame cost.
- `tools/build_android.ps1 -Player` stops when the list is stale, and `tools/check_public_apk.py` refuses an APK that holds any file of either list.

## 3. The tracks: size, memory, load

31 December 2026. **Import** is what a track adds to the base import (889 MB). The other columns come from one short run each on a Linux PC (NVIDIA RTX 4000 SFF Ada, shared with other jobs): phone preset, 540 rows, static reflections, 12 cars of one model where the table says nothing else, 1,100 ticks, and a game folder that held only what the phone would have. They are differences and ratios against Donington, not phone figures. **Memory** is the process's own memory plus its memory on the graphics card.

| Track | Import, MB | Memory, MB | GPU time | Main thread | Needs besides the track |
|---|---|---|---|---|---|
| Donington Park | 0 | 0 | 1.00 | 1.00 | - |
| Jarama | 68 | -35 | 1.23 | 1.03 | - |
| Istanbul Park | 84 | -81 | 1.24 | 1.15 | - |
| Spa Francorchamps | 102 | +464 | 1.18 | 1.06 | - |
| Nürburgring | 109 | +550 | 1.23 | 1.11 | - |
| Long Beach | 126 | +93 | 1.29 | 1.03 | - |
| Yokohama | 195 | -194 | 1.07 | 1.00 | - |
| San Francisco | 189 | +243 | 1.20 | 1.17 | - |
| Milan | 195 | +384 | 1.29 | 1.08 | - |
| Le Mans | 119 | +847 | 1.13 | 1.09 | - |
| Shibuya (night) | 126 | -228 | 0.95 | 0.97 | - |
| Washington, all routes | 75 | +364 | 1.21 | 1.07 | - (one route is in the base import) |
| Okutama | 182 | +322 | 1.41 | 0.93 | - ; 8 cars in this run, two models |
| Detroit | 208 | +522 | 1.21 | 1.24 | - ; two models in this run |
| Mount Haruna | 230 | -241 | 1.03 | 0.68 | - ; 2 cars in this run and 4 in traffic |
| Demolition Derby (Detroit) | 208 + 142 | -360 | 1.13 | 0.84 | - |

What I expected of the phone from that, before its measurement below:

- The owner's phone (Adreno 740, 540 rows) measured 55.1 FPS at Donington and 47.9 FPS in Washington, whose GPU time here is 1.21. A track at 1.29 should then run at about 45 FPS, above the goal of 40.
- The phone's races took 2,540 to 2,820 MB, Washington the most. Spa, Nürburgring and Detroit may need about 200 MB more than Washington, Le Mans about 500 MB more. Weaker phones will feel that first.
- Many different cars cost less memory than a large track. Against the same track with one car model, on the same PC: 24 Hours of Le Mans +310 MB, GT1 at Spa +190 MB, Prestige at Milan, the Le Mans Series at the Nürburgring and Prototype at Spa +50 to +70 MB. The 24 Hours of Le Mans is the largest race: about 1,150 MB more than Donington.
- Freezes cannot be judged on a PC (row 903). Tracks with much see-through scenery, such as Milan, Spa and Le Mans, are the ones to watch.

### Measured on a phone

31 December 2026, the owner's phone (Adreno 740): 12 Lacettis, autopilot, 1200x540, sound off, each start at 38 °C or less, a development build of this change (e1c327fd6). One race per track; the seconds count from about 22 s after the app's start. FPS are one-second values, "slowest tenth" is their tenth percentile. PSS is the app's whole memory. The build still had the old shader of the see-through scenery, so its freezes say nothing about the fix of row 903 (F2077).

| Track | FPS, median | Slowest tenth | GPU, ms | Highest PSS, MB | Freezes of 0.38 s or more | Loaded after, s | Measured, s |
|---|---|---|---|---|---|---|---|
| Yokohama | 58.2 | 53.7 | 13.9 | 2,406 | 0 | 10.0 | 140 |
| Donington Park | 57.5 | 52.3 | 13.9 | 2,528 | 1 | 11.2 | 136 |
| Istanbul Park | 54.2 | 42.6 | 15.8 | 2,578 | 4 | 11.7 | 135 |
| Jarama | 53.3 | 48.0 | 14.8 | 2,517 | 1 | 10.8 | 136 |
| Nürburgring | 51.1 | 46.1 | 15.0 | 2,729 | 4 | 12.5 | 156 |
| Shibuya (night) | 51.1 | 46.9 | 15.1 | 2,265 | 0 | 11.6 | 135 |
| Spa Francorchamps | 46.2 | 37.8 | 18.0 | 2,808 | 0 | 12.6 | 160 |
| Milan | 45.0 | 40.7 | 18.6 | 2,721 | 3 | 12.2 | 156 |
| San Francisco | 44.7 | 38.8 | 19.4 | 2,615 | 1 | 11.5 | 135 |
| Long Beach | 42.9 | 38.8 | 21.0 | 2,473 | 2 | 10.9 | 142 |
| Le Mans | 42.3 | 34.8 | 21.4 | 3,035 | 5 | 17.1 | 253 |

- Every median is above the goal of 40 FPS. The slowest tenth falls below it at Le Mans, Spa, San Francisco and Long Beach.
- No race crashed, lost the graphics device or missed a file. One picture of each track looks right, and Shibuya's road is dark asphalt with clear markings.
- The PC gave the right order of memory but too large steps: Le Mans took 507 MB more than Donington, not 847. It hid part of the GPU load: Le Mans took 1.54 times Donington's GPU time and Long Beach 1.51 times, not 1.13 and 1.29. For the phone's speed a new track has to run on the phone.

### What an event adds

"With cars" is the size of all cars of its field that the base import lacks:

| Event | Cars | With cars, MB | Tracks |
|---|---|---|---|
| GT Club | 1 | 133 | 14 |
| Demolition Derby | 1 | 142 | 1 |
| Touring Cars | 2 | 163 | 14 |
| Prestige | 2 | 173 | 14 |
| Open Wheel | 2 | 220 | 14 |
| GT2 | 2 | 228 | 14 |
| Pro Muscle | 6 | 373 | 14 |
| Drift Battle, Drift GP, Freestyle | 7 | 490 | 8, 9, 1 |
| Pro Tuned | 4 | 526 | 14 |
| GT1 | 6 | 581 | 14 |
| Prototype | 9 | 701 | 14 |
| Midnight Touge | 10 | 879 | 1 |
| Pro Touge | 12 | 1,035 | 1 |
| Le Mans Series | 13 | 1,176 | 5 |
| 24 Hours of Le Mans | 14 | 1,239 | 1 |

All tracks together are 2.0 GB, all cars 3.8 GB, everything 5.8 GB.

## 4. Order

1. **Done: the nine day circuits with today's cars**, Le Mans among them, measured on a phone.
2. **Done: Shibuya by night.** Its road was nearly white in the phone's picture mode (row 663, closed). It has no wet reflections there.
3. **Weaker phones** have not run any of the new tracks. Le Mans needs the most memory and has the lowest frame rate.
4. **First events with new cars:** GT Club, Touring Cars, Prestige. They cost 130 to 175 MB.
5. **Derby.** Small, one car model.
6. **Drift**, then **touge at Haruna.** A touge draws its opponent from 10 to 12 cars, so the import has to bring them all. Drawing only from the cars that are there would make it much smaller, but would no longer be the original's field.
7. **Fields of many models:** GT1, Prototype, the Le Mans Series and the 24 Hours of Le Mans, after a memory measurement with each (row 1111).
