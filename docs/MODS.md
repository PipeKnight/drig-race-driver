# Mods folder (files that shadow the original install)

27 November 2026, Claude Code. A general mods folder: files the player puts there under the game's relative paths are read instead of the original installation's files. This is the first step of the content packs in FIDELITY_BACKLOG rows 137 and 138 (policy F901, F902, F977, F979). The first users are replacement car liveries.

## 1. Where the folder is

The mods folder is `mods/` in the data dir ([SETTINGS.md](SETTINGS.md) section 2):

| Platform | Mods folder |
|---|---|
| The owner's checkout (the launchers start in the repository root) | `local\mods\` |
| Windows, portable | `DRIG-data\mods\` next to `drig.exe`; when that is not writable, `%APPDATA%\GRID Reassembly\mods\` |
| macOS | `DRIG-data/mods/` next to `DRIG.app`, or `~/Library/Application Support/GRID Reassembly/mods/` |
| Linux | `DRIG-data/mods/` next to the AppImage or `drig`, or `$XDG_DATA_HOME/grid-reassembly/mods/` |
| Android | `mods/` in the app's own storage: `adb push <mod folder> /sdcard/Android/data/org.reassembly.grid/files/mods/` (the same storage that holds `Grid/`, [ANDROID.md](ANDROID.md)). The in-app import does not copy mods yet. |

The setting `[game] mods` in `settings.ini` changes it:

- `auto` (default): `<data dir>/mods`;
- `off`: no mods, even when the folder exists;
- a folder: that folder; a relative one is relative to the data dir.

On computers DRIG makes the folder at its first start, and PC Settings > System opens it. A missing folder is the same as an empty one.

## 2. Layout and priority

Each mod is one subfolder. Inside it, files sit under the same relative paths as in the game folder. A replacement Lacetti livery 00:

```
mods/
  my-lacetti-livery/
    cars/lac/livery_00/textures_high/lac_tex_high_00.pssg
```

Rules (`grid_formats::game_fs`):

- Paths match without regard to case and `\` versus `/`, as on Windows. On Android, where storage is case-sensitive, `Cars/LAC/...` in a mod still shadows `cars/lac/...`.
- Mods apply in ascending order of their folder names, compared in lower case. When two mods supply the same file, the later name wins; the startup line counts this as a conflict. Prefix a name with a number (`10-…`, `20-…`) to set the order.
- A folder whose name starts with `.` or `-` is disabled: rename `my-mod` to `-my-mod` to switch it off without deleting it.
- Loose files directly in `mods/` (for example a downloaded archive) are ignored and counted as `skipped`. Extract the archive into a subfolder first. The startup line and PC Settings name archives that are still packed.
- An archive may bring folders of its own: when a mod's folder holds none of the installation's folders (`cars`, `tracks`, `database`, …), the nearest ones below that do are read, up to three folders down. A mod's `backup/cars` beside its `cars` is therefore not read.
- The game's folders directly in `mods/` (`mods/cars/...`) count as one mod, `loose`, which applies first.
- A folder in the game's own folder that holds a downloadable pack (`database/dlc-database-*.bin`, one or two folders down) counts as a mod too, and applies before all others.
- A file whose path the install does not have is added: the game sees it as if the install had it. A new `cars/<stem>/livery_NN` folder past the car's last original livery is an extra livery the player can choose (section 5).
- `drig-mod.ini` at the top of a mod folder is the mod's own settings file, never a game file (section 5).
- Directory listings are not merged. Nothing in the game reads game data through listings today.

The mods folder is read once at startup. Restart the game after changing it.

## 3. The startup line

The log gets one line:

```
mods dir=<folder> active=2 shadowed=2 added=0 lod_filled=2 conflicts=0 skipped=0 extra_liveries=0 order=[aston-gulf:1,lacetti-huff:1]
```

`active` is the number of mods with at least one file, `shadowed` the install files they replace, `added` the files the install does not have, `lod_filled` the other-LOD paths filled by section 4, `conflicts` the files more than one mod supplies, `skipped` disabled mods and loose files, `extra_liveries` the livery numbers only mods supply (section 5), and `order` each mod with its file count in priority order. `mods off` is logged when the setting is `off`; an unreadable folder logs an error and the game runs without mods.

## 4. Level-of-detail consistency

Many livery mods ship only the high-resolution package (`textures_high/<stem>_tex_high_NN.pssg`), not `textures_low`. Without a rule, a reader that picked the low package would show the original livery at that level of detail. The rule, for every path: when a mod supplies a file whose path names one level of detail and the install has the matching path for the other level, the mod's file also stands in for that other path, unless the same mod supplies it itself. The levels are the whole words `high`/`low` and `highlod`/`lowlod`, bounded by `/ _ . -` or the ends of the path. So `cars/lac/livery_00/textures_high/lac_tex_high_00.pssg` also answers `cars/lac/livery_00/textures_low/lac_tex_low_00.pssg`. A filled path takes its mod's priority, so a later mod's filled path wins over an earlier mod's own file.

Memory cost. DRIG today loads car liveries only from `textures_high`; far cars use the smaller mip levels of the same textures, so `textures_low` is never read and the fill costs nothing yet. If the phone build later reads `textures_low` to save memory, every filled path loads the high package instead: a car livery package is about 6.1 MB at high and 2.6 MB at low (Lacetti and DBR9 livery 00: 2,597,055 bytes low), so about 3.5 MB more per modded car, and the decoded textures grow by the same ratio. A mod that wants the phone saving supplies its own `textures_low` file, which then takes precedence over the fill.

## 5. Extra liveries and replacement liveries

A livery mod either replaces one of the car's liveries or adds a new one. The mod says which:

- Replacement (the default): the files sit under an existing livery number, `cars/lac/livery_00/...`, and the car's livery 00 looks different everywhere it is used (the player's car, and opponents that wear 00).
- Extra livery: a file `drig-mod.ini` at the top of the mod folder says

  ```ini
  liveries = extra
  ```

  Then each `cars/<stem>/livery_NN/` folder of the mod moves to the car's next free livery number: after the installation's liveries and the liveries of mods earlier in the order. The `_NN` number in the file names moves with it (`lac_tex_high_00.pssg` is read as `lac_tex_high_10.pssg` when the Lacetti has liveries 00 to 09). The original livery stays as it was. Two extra-livery mods for the same car get two numbers, in mod order. The same livery file can therefore be installed as a replacement or as an extra by adding or removing the manifest, without renaming anything.
- A mod without the manifest whose livery folder is already past the car's last original number (`livery_10` for the Lacetti) is also an extra livery, at that number.

The LOD rule of section 4 applies to an extra livery too: when the install has the other level for the mod's own number, the moved number gets it from the mod's file.

Choosing it:

- The event menu shows a Livery row after Car when the chosen car has extra liveries. It offers Original (livery 00) and each extra livery by its mod folder name; changing the car goes back to Original. The choice is saved with the other `[event]` keys and written to the race profile as `[game] livery = NN` ([EVENT_MENU.md](EVENT_MENU.md), [SETTINGS.md](SETTINGS.md)).
- `[game] livery = NN` or `--livery NN` picks any livery number directly. A number whose high-detail package exists neither in the install nor in a mod falls back to 00 with a log line. The log names the choice: `player_livery index=10 car=lac source=mod:<mod folder>`.
- Opponents count only the installation's liveries, so extra liveries stay the player's and the opponents' field is the original's. An opponent in the player's car whose own livery number equals the player's chosen one wears 00 instead.
- The driver's suit follows the player's livery when it is one of the installation's; an extra livery has no suit row and keeps livery 00's suit.

Career (F1134): the Car page of a team car whose model has extra liveries has a Livery row (the team livery, then each mod livery); the choice is saved per model and the player's car wears it in the team's events instead of the team livery. Team mates and opponents keep the database liveries.

Not done yet:

- Merged directory listings, if a later reader enumerates game folders.
- Importing mods through the Android picker.
- Packs as single archives: the folder takes extracted files only.

A folder with a downloadable pack of the original (its `database`, `cars`, `tracks` and other folders) is read as a pack unless "Extra content" is off ([DLC_PACKS.md](DLC_PACKS.md) section 4). The liveries of its cars are their own, not extra liveries.

## 6. Policy

The engine, the repository, releases and the README never download mods, never link to them and never name where to get them (FIDELITY_BACKLOG row 137, F977, F979). The engine only reads what the player has put in the mods folder. No mod files are committed; the tests use synthetic files (`game_fs` tests), and checks with real mods read ignored `local/` folders.

## 7. Implementation and checks

- `crates/grid-formats/src/game_fs.rs`: the overlay. `Overlay::scan` builds a map from lower-case relative path to the mod file; `install` makes it global once, and an overlay without files is never installed. `resolve(path)` maps a path under the game root to the mod file and returns every other path unchanged. `read`, `read_to_string`, `open`, `metadata`, `is_file`, `is_dir` and `exists` wrap the `std::fs` calls. Every read of game data in grid-app, grid-tools and grid-formats goes through them.
- `grid-app` scans and installs the overlay in `game_root()` right after the root is known, and prints the line of section 3.
- Extra liveries: `Overlay::scan` rewrites the keys of a `liveries = extra` mod (`livery_slot`, `move_livery`) and records every livery number the install lacks; `game_fs::extra_liveries(stem)` lists them for the event menu (`Catalog::extra_liveries`) and the log line. grid-app's `choose_player_livery` checks the wanted number, `load()` reads the player's livery package by it, and `livery_count` (opponents) reads the installation without the overlay.
- Without mod files no overlay is installed, `resolve` is the identity, and every read takes the same path as before: output is bit-identical. The grid-tools binaries (identity check, `grid-opponent-race`, `grid-soak`) never install one.
- Disk caches are keyed by content (the ETC2 texture cache hashes the decoded texture), so a mod cannot hit a stale cache entry.
