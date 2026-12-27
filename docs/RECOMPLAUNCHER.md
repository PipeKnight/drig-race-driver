# RecompLauncher support

How DRIG works with [RecompLauncher](https://recomplauncher.com): the manifest `recomplauncher.json`
at the repository root, the packages that carry it, and the setup and play paths the launcher runs.
Written to the launcher's agent guide and manifest schema `https://recomplauncher.com/schema/recomplauncher.json`
(format 1, JSON Schema Draft 7), checked on 2026-11-30.

## 1. Mapping

| Launcher | DRIG |
|---|---|
| input `game` (a folder holding `raceload.jpk`) | `--game-root DIR`: the player's own Race Driver: GRID (2008) PC install |
| `{data}` / `RECOMPLAUNCHER_DATA` (`{install}/recompdata`) | `--data-dir DIR`, and the data folder when only the variable is set (section 2) |
| `config` `main` (ini) | `{data}/settings.ini`, the real settings file ([SETTINGS.md](SETTINGS.md) section 1) |
| `settings` | five keys of that file: `[video] window`, `render_height`, `shadows`; `[osd] fps`, `speed_units` |
| `saves` | career (`career.save`, `career-event.txt`, `career-race.ini`, `career-race.result`), `event-menu.ini`, `settings.ini`, `camera.ini`, `speech-counts.txt` (how often the engineer's lines were heard), `playtest/time-trial-records.tsv` |
| `folders` | `logs` = `{data}/playtest`, `mods` = `{data}/mods`, `data` = `{data}` |
| `prepare` | `--check-game-copy DIR`, the headless data check on Set Up (same `program` list as `start`) |
| `start.program` | `DRIG-v<ver>-windows-x86_64.exe`, `DRIG-v<ver>-x86_64.AppImage`, `drig` (tarball) |

**Launcher Support box.** Since 25 December 2026 a game's page rates four things: Easy Setup (`start` and the
`game` input), Straight to Game (`"opens": "game"` in `start`), Game Settings (`settings`) and Cloud
Saves (`saves`). DRIG has all four: Play opens its own menu without another window before it. Only the
manifest inside a release's packages counts, so v0.1.4 and older show three of four.

`--game-root` with a value selects the player start (`player::start` returns `Start::Menu`), the
same as a plain double-click. The caches (`texture-cache`, `graphics`, `replay-cache`) live in the
data folder too but are not saves: they rebuild from the game files.

The file picker looks for `raceload.jpk`, spelled the same in the Steam and GOG copies (F1085:
the GOG executable is `GRID.exe`, which a case-sensitive Linux check of `grid.exe` would miss). On Set Up, DRIG checks the car and track
directories, reads the installed race and vehicle database, and validates the race-load
archive's table. It reports a rejected folder directly to the launcher's input row.
The check reads the installation in place and needs no executable fingerprint.
It is a compatibility check on core data. RecompLauncher's Verified badge currently
uses known file CRCs or console IDs, neither of which identifies a GRID PC directory.

The check finds `cars`, `tracks`, `raceload.jpk` and the database files in any letter case, as
the game does on Linux (`install::resolve_case`). `prepare.program` is the same list as
`start.program`: the launcher finds an `.AppImage` entry under any name and, on Linux, starts its
`AppRun` (manifest schema, `programs`). The tarball supplies `drig` and the Windows ZIP the
release EXE. The `player::tests` launcher test fails when the two lists differ or name another version.

## 2. Data folder under the launcher

`settings::choose_data_dir` takes `RECOMPLAUNCHER_DATA` first on desktop when it holds an absolute
path; the log says `data_dir mode=recomplauncher`. Without the variable the order is unchanged
(`local/`, Android, portable `DRIG-data`, per-user folder). `--data-dir` still overrides
everything, and the manifest passes it too.

The variable matters on Linux: the launcher unpacks the AppImage and runs its `AppRun` with
`APPDIR` set and `APPIMAGE` unset, and nothing may be written under `{install}/usr/`. A start
without arguments would otherwise put `DRIG-data` next to `usr/bin/drig`.

## Mods catalog integration

The built-in DRIG overlay reads `{data}/mods/<package>/<game-relative path>`.
RecompLauncher's current Thunderstore installer flattens archives and only accepts
its supported file types. Its GameBanana installers target NRM, OTR and Hedge Mod
Manager layouts. To support DRIG, a launcher installer would need to preserve the
relative paths under a per-package directory and install into the launcher's
`{data}/mods`, so enabling, updating and removing one package leaves the other
packages and original installation intact. A catalog entry for DRIG and testing a
real install are also needed before declaring a provider in the release manifest.

## 3. Updates

DRIG's in-app update check ([UPDATES.md](UPDATES.md), backlog row 131) stays off when
`RECOMPLAUNCHER=1`: it never asks, never sends a request and never replaces files. The launcher
updates the game itself.

## 4. Where the manifest goes

| Package | Place |
|---|---|
| `DRIG-v<ver>-linux-x86_64.tar.gz` | `DRIG-v<ver>-linux-x86_64/recomplauncher.json`; the launcher unwraps the single top folder |
| `DRIG-v<ver>-x86_64.AppImage` | `/recomplauncher.json` at the AppDir root |
| `DRIG-v<ver>-windows-x86_64.zip` | top level: the exe, `recomplauncher.json`, `DRIG-v<ver>-LICENSES.txt` |
| `DRIG-v<ver>-windows-x86_64.exe` | none: a bare exe cannot carry a file; it stays the direct download |

`tools/package_linux.sh` copies the file into both Linux packages. `tools/package_desktop.ps1`
writes the Windows zip and checks that the manifest names the exe it builds
(`recomplauncher=ok|stale` in its verdict); `tools/package_linux.sh` does the same for the AppImage.

The guide's places for the file are the AppImage root, the top of a zip, the launcher's catalog,
and the repository root on Forgejo/Gitea only; it treats a bare `.exe` release asset as an
installer, its last choice. The owner's rule of 2026-11-24 published the Windows build as a bare
exe only; on 2026-11-30 the owner added the zip for RecompLauncher, so the listing's Windows
release-file pattern points at `DRIG-v*-windows-x86_64.zip` and the executable name stays the same.
The standard ZIP also includes `nvngx_dlss.dll` and `DLSS-LICENSE.txt` at
the top level. Keep these files together when installing manually.

The macOS DMG is not covered; the guide wants a zip holding the `.app` and the manifest.

## 5. Upkeep per release

`start.program` names the versioned files, so each version bump updates the three names. Two
checks catch a stale manifest: the grid-app test
`recomplauncher_manifest_matches_the_player_flags_and_settings` (it also parses every settings key
through `Settings::apply` and checks the start arguments) and the `recomplauncher=` field of
`package_desktop.ps1`.
