# DRIG for Windows and Android: player notes

Source of the Windows and Android sections of the release notes. Nothing packages this
file: the release publishes the program itself, `DRIG-vVERSION-windows-x86_64.exe`,
with `DRIG-vVERSION-LICENSES.txt` and `SHA256SUMS.txt` (tools/package_desktop.ps1,
docs/SETTINGS.md section 6), plus `DRIG-vVERSION-windows-x86_64.zip` for Windows and RecompLauncher
(the same exe, NVIDIA runtime, licence notices and `recomplauncher.json`)
and `DRIG-vVERSION-android-arm64.apk` (section "Android").

DRIG is an independent, open-source engine for Race Driver: GRID (2008),
written in Rust. It is not made, endorsed or supported by Codemasters.

No game data is included. DRIG reads the files of your own purchased copy of
GRID for Windows from Steam or GOG. On Android, copy that installation to your phone and select its folder.

## Start

1. Install GRID (2008) on this computer.
2. Extract the whole Windows ZIP to a writable folder. Keep `nvngx_dlss.dll`
   beside the exe for DLAA and DLSS on compatible RTX cards. The standalone
   exe also runs without the DLL. DRIG-data is created on first start.
3. Start the exe. Video → Anti-aliasing defaults to Auto. Races use DLAA on
   supported RTX cards with the runtime and SMAA otherwise. You can also
   select SMAA, DLAA or a DLSS preset yourself.

You can check the download against SHA256SUMS.txt, for example with
`Get-FileHash DRIG-vVERSION-windows-x86_64.exe` in PowerShell.

DRIG checks Steam libraries first and can also detect a registered GOG install on Windows. To select a different installation,
pass the game folder each time (a shortcut or a launcher can do this):

    DRIG-vVERSION-windows-x86_64.exe --game-root "D:\Games\GRID"

or write it once into DRIG-data\settings.ini:

    [game]
    root = D:\Games\GRID

The main menu offers GRID World (the career), Race Day and Exit, as in the
original; `--career` opens GRID World directly.

`--help` lists every player option: full screen or window, resolution, render
scale, quality, starting a race on a track directly.

## Your data

Settings, records, replays and the run logs are kept in the DRIG-data
folder next to the exe, so the whole game stays in one folder you can move or
delete. If that folder cannot be written (for example under Program Files),
DRIG uses %APPDATA%\GRID Reassembly instead. `--data-dir DIR` picks another
folder.

Every start writes its own log, DRIG-data\playtest\drig-<UTC time>-<revision>.log;
the newest file is the last run. DRIG keeps the 10 newest and deletes older
ones. Attach the log of the run that went wrong to a bug report.

Earlier test builds kept their data in %APPDATA%\GRID Reassembly. To keep
it, copy settings.ini and the playtest folder from there into DRIG-data.

## Changes in v0.1.5

- **Downloadable packs.** If you own the files of the 8 Ball Pack, the Prestige Pack or the V8
  Supercars pack, unpack them into the `mods` folder and start DRIG again: their cars and the
  Bathurst circuit are then in Race Day and in the career. How to do it, step by step:
  https://github.com/PipeKnight/drig-race-driver/blob/main/docs/PLAY_WITH_DLC.md. DRIG also adds the
  Porsche 911 GT3, which the original game holds but never sold, and lines of your race engineer
  that the original never plays. To play the original game only, choose **Options > PC Settings >
  System > Extra content > Original game** and start DRIG again. Not on Android yet, and not tried
  on a Mac yet.
- **Career.** A new career now starts as in the original: a first race in San Francisco, then driver
  offers until you can found your own team, with a guide who talks you through the pages. My Team,
  team mates, sponsors, rankings and licences have the original's look instead of plain lists. Race
  intros show the race's title and introduce a driver, and Race Options and Test Drive are new.
- **Menus.** The garages behind the menus have the original's light, parked cars and people at work,
  and headings and menus have its solid metal letters. The loading screen has the original's light
  and picture too. Leaving the game asks first.
- **Picture.** On a computer, more of the track (scenery, water, haze and trees) is lit by the
  original's formulas, by day and at night. Cockpit gauges and glass are closer to the original.
  Spectators turn their heads to your car, and those close to the track cast shadows. Brake and
  reversing lamps light up, and cars wear their race numbers.
- **Tyre smoke** no longer jumps between white and grey, and a hard start smokes as thickly as in
  the original.
- **Replays** show lamps, sparks and scrapes. They no longer stay dark when the game renders below
  the window's size, as phones do and Macs often do; phones get a Back button there. The track
  cameras follow the cars smoothly, and grass no longer blinks.
- **Driving and rivals.** Cars lean less in bends, as in the original. Rivals run wide and free
  themselves from jams much as in recordings of the original, they no longer keep pushing against a
  broken barrier rail, and Midnight Touge has oncoming traffic. Open Wheel and Prototype races start
  on Shibuya's short sprint.
- **Crashes and damage.** Contacts throw sparks, splinters and dust, which is lighter in the
  enhanced graphics than in the original, and lights, glass and spoilers leave with the part they
  sit on. Hanging bumpers ride on the road without trembling, and loose boot lids tremble far less.
  Radiators steam, a flat tyre throws sparks from its rim, a headwind can lift a loose bonnet and
  tear it off, and a car keeps its shadow after it has lost a part. A very hard crash ends the race.
- **Sound.** Each of your tyres sounds from its own wheel; with surround sound or 3D headphones,
  engine, exhaust and gearbox have their own places too. Scraping parts, steam and burst tyres are
  heard. Voices follow the game's language and the engineer uses your name; you can choose both in
  PC Settings > Audio.
- **Race display.** The drift meter shows only from the bumper and the bonnet, as in the original.
  **PC Settings > System > Drift meter > All views** brings it back everywhere. The rev counter
  shows the right revs in every car.
- **Performance.** On my desktop PC, seven races with the same settings average about 107 instead of
  92 FPS at 1440p and about 106 instead of 102 FPS at 1080p.
- **Android (experimental).** At 540 lines on my phone (Adreno 740), Donington by day with 12 cars
  runs at about 55 instead of 33 FPS. Short freezes are rarer, not gone. Collisions have their
  sounds again. On slow phones a race keeps its speed when the frame rate drops. The map now stands
  in the upper left corner and the speedometer in the upper right one, in all views and with every
  way to steer. Buttons you moved by hand stay where you put them; for the new arrangement choose
  **Settings > Controls > Edit touch layout > Reset all**, then **Done**. The import accepts a game
  folder with language patches. **If you update from v0.1.4, DRIG asks once for a few more files of
  your GRID folder.**

## Changes in v0.1.4

- **Rivals.** Every rival drives with their own skill at the difficulty the original gives them,
  makes the original's kinds of mistakes and steers away from a car they touch. More rivals
  reach the finish, for example in San Francisco and at Spa.
- **Crashes and damage.** Loose doors, bonnets, boots and bumpers hang and swing on joints, and
  a door that swings shut can latch again. Contacts between cars and with narrow barriers are no
  longer missed. Loose pieces stay on the road.
- **Menus.** All player options are in PC Settings now: video, audio, controls with
  your own keys, and game options. Menus, the career pages and Race Day work with the mouse and
  show the buttons of your gamepad.
- **Game folder.** If DRIG does not find GRID, or the folder in the settings is wrong, a page
  says so and names the settings file. Before, the program could close without a word. On
  Windows and Linux the folder cannot be chosen inside DRIG yet.
- **Race display.** Text, colours, rev counter and start lights follow the original, and the
  first lap counts from GO. PC Settings > System sets the size of the display and its distance
  from the screen edges, down to 0 %, where it touches them; the default, "Original", matches the
  original.
- **Races.** Pro Touge and Midnight Touge have the original starting order and results between
  the two runs. Cars are ranked by the gates they passed, and rivals keep their points across
  the races of an event.
- **Scenery.** Spectators react to crashes near them, marshals wave cloth flags, and trees,
  flags and tethered props move in the wind and in the wake of passing cars.
- **Replays.** Drivers sit in their cars, and headlights, mirrors and glass follow the replay.
- **Sound.** Menus, garage, loading pages and race intros have their sounds. Loose parts rattle
  and slam, track objects break audibly, engines stall and start, exhausts bang with their
  flames, and the Demolition Derby has an intro.
- **DLSS and DLAA.** The Windows ZIP includes NVIDIA's runtime. On supported RTX cards races use
  DLAA by themselves, and Video, Anti-aliasing offers four DLSS presets.
- **Performance.** On my PC (Core i7-12700, RTX 4070, default settings) a race runs at about
  twice the frame rate of v0.1.3: Le Mans at 1440p went from 43 to 79 FPS, Donington at 1080p
  from 57 to 99 and Shibuya at 1440p from 40 to 85. Memory stays level from race to
  race. On the first start the track is complete when the race begins, and a line shows how many
  graphics pipelines are ready.
- **macOS.** MetalFX Temporal upscaling, steadier frame pacing and fewer hitches, most of all in
  Le Mans 24 Hours. Cars have their contact shadows and reflections on the road again.
- **Android (experimental).** New touch controls: buttons with pedal and gear symbols, four ways
  to steer (drag, buttons, stick, tilt), a layout editor and a left-handed layout. Races start
  on GPUs that cannot prepare draw lists themselves, such as Mali GPUs with older drivers
  (issue #102). This was reproduced and checked on a PC, not on such a phone.

## Changes in v0.1.3

- **Graphics.** Desktop races use the Enhanced look with the original track colour grading,
  tint, bloom and vignette by default; `--no-type2`, `--no-tint`, `--no-bloom` and
  `--no-vignette` turn them off. Dynamic car reflections are on by default on PCs with a
  discrete GPU. More original detail is back: hot brake discs glow, cars and their windows
  gather dirt, the driver, wheels and exhausts are lit as authored, and laser signs, animated
  signs, light shafts and reflective roads look as in GRID. Distant trees no longer show small
  holes.
- **Fixes.** A shader bug that crashed AMD Radeon GPUs on Vulkan at the race start is fixed
  (issue #103). Android devices without BC texture support, such as phones with Mali GPUs, get
  past the loading screen (issue #102). Windows no longer flash white while loading, and
  opponents no longer jump forward at the start of a race after a long first shader warm-up. On
  Linux, game files are found even when the letter case of their names differs.
- **GPU errors.** If the graphics driver loses the device, DRIG writes `gpu-device-lost.txt`,
  shows a message and exits instead of crashing. The next start avoids the failed backend or
  uses safe video settings. The DX12 device hang on Radeon from issue #103 is now reported in
  detail, but its cause is not yet fixed.
- **Race Day.** The setup screens use the original menu rows, page headings, car and route
  previews and the garage backdrop. You can pick stock liveries and set race options and Driver
  Assists before the race loads. Pro Touge and Drift GP play their original intros, and Drift GP
  ends with the rival results scene, its score counters and sounds.
- **Career.** The 13 events that were missing now appear: Drift GPs, drift battles, Pro and
  Midnight Touge, demolition and drift freestyle.
- **Achievements.** 23 of GRID's 54 achievements unlock in real races, and new unlocks appear on
  the results screen.
- **Racing.** Cars slipstream each other, line up in their grid slots as in the original and
  react differently at each start. A car no longer passes through thin track objects at speed.
  Brake calipers steer with their wheel and, on cars built that way, come off with it. Cockpit
  mirror glass stays on its housing when the mirror is dented or torn off.
- **Audio.** Sound no longer freezes or loops after a wreck, a retirement or the race end.
  Replays are heard from the replay camera, without silent gaps. Ten cars regain their gear
  whine, parts that come off and cars tumbling in the air make their sounds, the HRTF headphone
  mode no longer stutters, and a limiter keeps loud crashes from clipping.
- **Performance.** Dynamic car reflections cost much less: Donington at 1280x800 on an RTX 4070
  runs at 114 FPS with them against 133 with static reflections, where the old dynamic mode gave
  about 30. Le Mans 24 Hours spends far less time on its day-night lighting, and car lamp
  reflections need fewer render passes.

## Changes in v0.1.2

- **GOG on desktop and Android.** DRIG accepts the GOG offline edition of GRID
  (build 50950840988584044). Windows finds a registered GOG install when Steam GRID is absent.
  Use an explicit game folder to select GOG on Linux or when both editions are installed.
  On Android, choose the copied GOG game folder just as you would a Steam installation.
- **Career.** Open GRID World from the main menu. Continue a saved event, advance to the next
  round from Results and quit to the garage from the pause menu.
- **Linux.** The AppImage bundles the XKB libraries needed by X11, and DRIG shows setup
  instructions if it cannot find GRID.
- **Audio.** Spatial mixing supports stereo through 7.1, with an optional headphone HRTF mode.
- **Graphics.** The Vulkan renderer keeps a shader pipeline cache between runs.

## Changes in v0.1.1

- Android: the release now has a signed phone APK (section "Android"). The
  menu and the races run in one app, Back goes one screen back, and Back in
  the main menu asks before it closes the game.
- RecompLauncher: `DRIG-v0.1.1-windows-x86_64.zip` carries the exe with the
  launcher's `recomplauncher.json`, and both Linux packages carry it too. Under
  the launcher DRIG keeps its data in the launcher's data folder.
- Mods folder: files in `DRIG-data\mods\<mod name>\` are read instead of the
  game's files with the same relative path; a mod livery is offered as an extra
  livery beside the original ones (docs/MODS.md). `[game] mods = off` in
  settings.ini turns mods off.
- The log moved: each start now writes its own file in DRIG-data\playtest
  (drig-<UTC time>-<revision>.log, the 10 newest kept) instead of
  DRIG-data\drig.log and drig.previous.log. Old drig.log files are left as
  they are; delete them when you no longer need them.
- Fixed: the drift cars (Silvia, RX-7 and the others) no longer retire on the
  grid at Yokohama and Long Beach.
- With keyboard or pad steering the cockpit steering wheel follows the front
  wheels faster (centre to full lock in 0.33 s instead of 0.5 s); a wheel
  device is unchanged.
- Graphics: route cloth (banners and flags) appears on every layout whose
  installed data has it; race numbers no longer flatten the rest of the
  livery's detail; distant spectators take the track's lighting; spectator
  camera flashes follow the original's timing and view.
- The window titles say DRIG. Race logs no longer show the two
  `slab_allocator` "Use-after-free" error lines.
- New setting `[video] refresh_pacing = auto|on|off` (docs/SETTINGS.md):
  paces frames to an even divisor of the display's refresh rate. `auto` is
  off on Windows and Linux, so nothing changes there unless you turn it on.

## Updating

The first time the menu opens, DRIG asks whether it may look for new versions
on GitHub once a day. With Yes, a newer release shows as the first menu row:
select it to download and check the new exe, select again to restart into it.
If the new version does not start, the old one comes back by itself. Only DRIG's
own release files are downloaded, never game files. To change your answer, set
`[update] check = on` or `off` in `DRIG-data/settings.ini` (docs/UPDATES.md).

You can always update by hand: download the new exe into the same folder and
delete the old one. Both versions use the same DRIG-data.

## Android

The release also has `DRIG-vVERSION-android-arm64.apk`. Like the exe it holds
no game data: on the first start it copies the needed files from your own
GRID folder (docs/ANDROID.md, "Importing the game data").

You need Android 12 or newer on a 64-bit ARM phone (almost every phone since
2019; there is no 32-bit or x86 build). During the import the phone needs
room for the copied GRID folder (up to 11 GB) plus the 850 MB the app keeps, and more for
the tracks you add.

1. Copy the GRID folder of your Windows installation (Steam:
   `steamapps\common\Grid`, the folder with `grid.exe`) to the phone, into a
   sub-folder such as `Documents/GRID`. Android's folder picker cannot choose
   the storage root or `Download` itself.
2. Copy the APK to the phone, open it in the Files app and allow that app to
   install unknown apps. If Play Protect warns about an unknown developer,
   choose "Install anyway".
3. Start **DRIG**, tap **Choose GRID folder** and pick
   `Documents/GRID`. The app checks the files, copies the 1966 it needs
   (about 850 MB) and then opens the menu. If the import is interrupted, the
   next start offers **Continue**.
4. After the import you can delete `Documents/GRID`. Keep it if you want to add
   more tracks later (next section).

### More tracks and events

The first import brings Donington Park and one route in Washington, the
Chevrolet Lacetti and the Dodge Viper. Everything else in Race Day can be added from the same
GRID folder. There is nothing to pick out by hand: copy the whole folder as in
step 1, and the app takes the files that a choice needs.

1. On the first start, tap **Add tracks and events** before you choose the
   folder. Later, open **Race Day** and choose **More Tracks and Events**, the
   last entry; the game closes and the list opens.
2. Tick what you want. The list shows the size of each choice, and below it the
   sum, the free space and what is still needed.
3. Tap **Copy** (**Done** on the first start, then **Choose GRID folder**). If
   the copy is interrupted, the next start offers to continue. **Play without
   them** there removes the unfinished tracks and events again.

Every track runs with the cars that are already there: a **Custom Race** on each
of them, and a time trial where the track has a lap. A road such as Mount
Haruna's is a duel against one car, and Yokohama has drift areas as well.

| Track | Size | To know |
|---|---|---|
| Jarama | 65 MB | |
| Washington, all routes | 72 MB | not tried on a phone |
| Istanbul Park | 80 MB | |
| Spa Francorchamps | 97 MB | needs more memory than Donington |
| Nürburgring | 104 MB | needs more memory than Donington |
| Le Mans | 114 MB | needs the most memory and runs slowest |
| Long Beach | 120 MB | |
| Shibuya | 120 MB | at night; phones show the road without wet reflections |
| Okutama | 173 MB | not tried on a phone |
| San Francisco | 180 MB | |
| Milan | 186 MB | |
| Yokohama | 186 MB | with the drift areas, which were not tried on a phone |
| Detroit | 198 MB | not tried on a phone |
| Mount Haruna | 220 MB | not tried on a phone from this list |

An event such as GT Club or Touring Cars brings its cars and then runs on every
track you have that belongs to it. Small ones are GT Club (127 MB), Demolition
Derby (135 MB with its cars, plus Detroit), Touring Cars (155 MB) and
Prestige (165 MB). Fields with many different cars are much larger, up to
1,183 MB for the 24 Hours of Le Mans, and need more memory. None of these
events has been tried on a phone yet.

A newer APK installs over the old one and keeps the imported files. A test
build from someone else is signed with another key: Android then refuses the
update, and uninstalling first also deletes the imported files, so the next
start imports again.

Problems are written to `Download/GRID-Reassembly` (`import-*.txt` for the
import, `log-*.txt` for the game); attach them to a bug report.

## Licence

DRIG is free software under the GNU General Public License, version 3 or
later. DRIG-vVERSION-LICENSES.txt holds that licence and the notices of the
libraries and the font the exe includes.

Source code: https://github.com/PipeKnight/drig-race-driver
