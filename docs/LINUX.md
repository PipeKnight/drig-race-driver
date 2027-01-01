# Native Linux build

Builds the Rust engine for Linux x86_64 and packages it as a code-only `.tar.gz` and AppImage
(backlog row 135). The packages contain only our code and licences, never GRID files. To drive,
the player points the engine at a GRID installation they own (Steam on Linux runs the game through
Proton, or a copy from Windows). This does not run or convert the original Windows executable.

## Packages

| File | Contents |
|---|---|
| `DRIG-v<ver>-linux-x86_64.tar.gz` | folder `DRIG-v<ver>-linux-x86_64/` with `drig`, `LICENSE`, `LICENSES/`, `README.txt`, `build.json`, `recomplauncher.json` |
| `DRIG-v<ver>-x86_64.AppImage` | the same files plus XKB runtime libraries in a type 2 AppImage (squashfs), `recomplauncher.json` at its root; start with `chmod +x` and run |
| `SHA256SUMS.txt` | one line per package |

The tarball also suits launchers inside a Flatpak sandbox, where an AppImage cannot mount itself.

### Data folder

Both packages are portable (row 129, `settings::portable_anchor`). The tarball keeps
settings, records, replays and logs in a folder next to `drig`. The AppImage keeps them next to
the `.AppImage` file: its runtime sets `$APPIMAGE` to that file and the engine anchors the data
folder there, never inside the read-only mounted image. `--data-dir DIR` overrides both. Under
RecompLauncher, which runs the unpacked AppImage without `$APPIMAGE`, `RECOMPLAUNCHER_DATA` gives
the folder ([RECOMPLAUNCHER.md](RECOMPLAUNCHER.md)).

### Game files

`--game-root` defaults to discovery (`grid_tools::install::steam_roots`/`discover`). It looks in
`~/.steam/steam`, `~/.local/share/Steam` and the Flatpak Steam
(`~/.var/app/com.valvesoftware.Steam/.local/share/Steam`), plus every library their
`steamapps/libraryfolders.vdf` lists. It also checks the Windows Steam client in a Wine prefix
(`$WINEPREFIX` or `~/.wine`, `drive_c/Program Files (x86)/Steam`). Steam with Proton installs GRID
in the ordinary library (`steamapps/common/Grid`); the Proton prefix `compatdata/12750` holds only
the original's saves and is not needed.

If the engine cannot find a Steam installation and no game root is configured, the menu
shows how to point it at the original files. The message is available offline and uses no GRID data.

Case: GRID's files have Windows spellings (`Osd`, `ActionMap`, ...), and Linux file systems are
case-sensitive. The engine opens data through manifest spellings and the case-insensitive
`FileIndex`; a Donington race from a case-sensitive ext4 copy had no case-only misses (see "What
was tested").

## Requirements

- x86_64 and glibc 2.35 or newer (`min_glibc` in `build.json`; Ubuntu 22.04, Debian 12, SteamOS 3
  and newer). Derived from the binary's symbol versions: the newest non-weak one is GLIBC_2.35
  (`hypot`); Rust's std references `pidfd_spawnp@GLIBC_2.39` weakly and falls back without it.
  Not run on an older distribution.
- A Vulkan driver (Mesa RADV/ANV/NVK/lavapipe or a vendor driver).
- X11 or Wayland.
- ALSA: PulseAudio and PipeWire provide it.
- The AppImage needs FUSE 2 (`libfuse2`), or run it as `./DRIG-....AppImage --appimage-extract-and-run`.

### Quitting

DRIG ends at once when it is left: it writes its last log lines and skips the exit handlers of the
loaded libraries (`log_out::exit`). NVIDIA's driver (seen in 620.73.04) often crashes or loops for
ever in its own, because the graphics devices of the screens still live
(F2081).

## Building

### Build host

Use Ubuntu 22.04 for the public AppImage to keep the executable and bundled XKB
libraries compatible with glibc 2.35; `package_linux.sh` refuses a newer requirement. Install the
distro packages `libxkbcommon-x11-0` and `libxcb-xkb1` in the build environment as well.
Release packages are built by `.github/workflows/release-packages.yml` on `ubuntu-22.04`.

Locally: Ubuntu 22.04 in WSL2 (`package_linux.ps1 -Distro`, default `Ubuntu-22.04`). Build on
the ext4 filesystem (`~/drig-build`), never on `/mnt/c`. On 2026-12-07 the build PC had only
`Ubuntu-24.04`, whose glibc 2.39 XKB libraries fail that check.

```sh
sudo apt-get install build-essential pkg-config git curl ca-certificates file xz-utils \
  libasound2-dev libudev-dev libwayland-dev libxkbcommon-dev libx11-dev libxcursor-dev \
  libxkbcommon-x11-0 libxcb-xkb1 libxi-dev libxrandr-dev libvulkan1 mesa-vulkan-drivers \
  vulkan-tools libfuse2 desktop-file-utils
curl https://sh.rustup.rs -sSf | sh -s -- -y --profile minimal --default-toolchain none
rustup toolchain install 1.99.0 -c rustfmt -c clippy   # rust-toolchain.toml selects it
```

Versions recorded in the F-entry that added this document.

### Packaging

From Windows, one commit, under the build lock:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File tools\package_linux.ps1 -Commit <sha>
```

This checks out exactly that commit in `~/drig-build` and runs `tools/package_linux.sh`. The
packages go to the main checkout's `local/release/v<ver>/`. On Ubuntu 22.04, from a clean
checkout:

```sh
tools/package_linux.sh --version 0.1.1 --out OUT --tools TOOLCACHE
```

The script builds the player build, `cargo build --release --locked -p grid-app
--no-default-features --features names` (no developer tooling, row 132; system names in panic
messages, row 514; `--cargo-args` replaces the feature
arguments), with `GRID_BUILD_REVISION` set so `drig --version` prints
`DRIG <ver> (revision <12 hex>)`, plus `-dirty` for a test package from a changed checkout. It fetches the pinned
appimagetool 1.9.1 and AppImage type2-runtime 20251108 from their official GitHub releases into
the tool cache, and checks their SHA-256 on every use. Tar entries are sorted with fixed owner and
mtime (the commit time), and gzip carries no name or time. Ends with a `VERDICT` line.

## What was tested

Only WSL2 with WSLg on the build PC (Windows 11, WSL 3.0.5.0, WSLg 1.0.79, kernel
6.18.58.1-microsoft-standard-WSL2, Ubuntu 24.04.5). Its only Vulkan device is Mesa's CPU renderer:
`renderer adapter="llvmpipe (LLVM 20.1.2, 256 bits)" backend=Vulkan` (Mesa 25.2.8), about
3 frames per second. **No real GPU driver was tested**; this says nothing about AMD, Intel or
NVIDIA drivers on a real Linux machine. The F-entry that added this document has the exact runs.

| Check | Result |
|---|---|
| `cargo build --release -p grid-app` (Rust 1.99.0) | builds unchanged, 0 warnings |
| `--help` (plain binary, AppImage with FUSE, AppImage `--appimage-extract-and-run`) | rc 0 |
| Windowed Donington race, scripted 300 ticks, game root on `/mnt/c` (the Windows install, read-only) | `drive_script_complete ticks=300` |
| The same from a case-sensitive ext4 copy of the install, under `strace` | 300 ticks, same final pose; 4 missing paths, all absent in any casing (optional files), 0 case-only misses |
| The same race from the AppImage (FUSE) | 300 ticks |
| Packages | tar listing and `build.json` as specified, `min_glibc` 2.35 |
| v0.1.0 candidate files (player build of e4e5b0c9): `--version`, `--help` (tarball, AppImage with FUSE, AppImage extract-and-run) | `DRIG 0.1.0 (revision e4e5b0c9b99e)`, rc 0, no developer flags |
| v0.1.0 candidate files: the race above without `--data-dir` (tarball and AppImage with FUSE) | 300 ticks; `DRIG-data` created next to `drig` and next to the `.AppImage` |
| v0.1.0 release files (player build of 1ed1b050): `--version`, `--help`, menu start with only `--game-root PATH`, `--list-tracks --game-root PATH`, no Steam library present; the race above from the tarball | `DRIG 0.1.0 (revision 1ed1b05002e4)`; `built screen=Menu ok=true`; 77 routes, rc 0; 300 ticks (F908) |
| Simulation without a window (row 86, source 068b4535): `grid-opponent-race` for the four `tools/identity.tsv` scenarios, game root on `/mnt/c` | all run; every hash differed from Windows (libm, PLATFORMS_AND_INPUT_RESEARCH.md 1.3); equal since row 885 ([TOOLCHAIN.md](TOOLCHAIN.md) "The same race on every system") |
| The solo and derby identity runs from an ext4 copy of every file they open (traced with `strace`) | the same output as from `/mnt/c`; every opened name already matched the disk spelling |
| `grid-soak quick` (release) | 24 scenarios, 0 failed, 0 auto-resets, no losses, 92 s |

Not tested:
- real GPUs and their drivers, frame rate, X11 versus Wayland differences on real desktops
  (WSLg offers both; winit chose its default);
- audio: WSL has no ALSA card (`cannot find card '0'`), the engine runs without sound;
- gamepads, wheels and force feedback;
- glibc older than 2.39 at run time, other distributions, Steam Deck;
- other tracks and cars on case-sensitive storage (Android has long read the same data through
  the same lookups).

The game folder can also be set as `[game] root = PATH` in the data folder's `settings.ini`
(docs/SETTINGS.md); `--game-root` overrides it. The player build ignores the `GRID_GAME_ROOT`
variable, like every `GRID_*` variable (F906).

## Checklist for a real Linux machine (row 135, owner)

Nothing below has been run yet; row 135 stays open until it has. Use the release tarball or
AppImage of the version under test, a GRID installation the player owns, and a terminal, so the
run log stays on screen (start from a file manager instead to check the `DRIG-data/playtest` log).
Note the distribution, kernel, desktop session (`echo $XDG_SESSION_TYPE`), GPU and driver
(`vulkaninfo --summary`), and the audio server (`pactl info | grep 'Server Name'`).

| # | Step | Pass when |
|---|---|---|
| 1 | `./drig --version`, `./drig --help` | version and revision print, rc 0 |
| 2 | `./drig` (no arguments; Steam library with GRID in a standard place) | the menu opens; log has `renderer adapter=…` naming the real GPU and `backend=Vulkan`, not llvmpipe |
| 3 | The same with `--game-root PATH` for a copy outside Steam | the menu opens; `--list-tracks` lists 77 routes |
| 4 | One race each on Donington, a street track (Washington or Yokohama) and a night track, 3 laps | no missing-texture or case-miss lines in the log (`grep -i "missing\|not found"`); frame rate in the `frame_stats` lines (F9 shows it) |
| 5 | Sound: menu clicks, engine, tyres, collisions, the volume in the pause menu | audible on PipeWire or PulseAudio; no `cannot find card` line |
| 6 | Pad: an Xbox or PlayStation pad, then a second pad plugged in during the menu | the menu and the car respond; steering, throttle and brake are analogue; rumble if the pad has it |
| 7 | Wheel (if any) | steering and pedals respond. Force feedback is Windows-only today (DirectInput, docs/FORCE_FEEDBACK.md); note what the wheel does |
| 8 | Wayland and X11 sessions (log out and pick the other) | both open, go fullscreen with `--fullscreen` and return to the desktop on exit |
| 9 | AppImage double-clicked in the file manager, and `--appimage-extract-and-run` | starts; `DRIG-data` appears next to the `.AppImage` |
| 10 | Steam Deck (if available), desktop mode | as 2, 4, 5 and 6 with the built-in controls |
| 11 | Update check (from the first release after v0.1.1 that has it, docs/UPDATES.md): answer Yes, install the next release from the menu with the AppImage | the AppImage is replaced, the new version starts; the tarball only links to the release page |

Send back the log files of the failing steps (`DRIG-data/playtest/*.log`, or the terminal output)
and the notes above; they contain no personal data beyond file paths.
