# Native macOS build

Build the Rust engine on a Mac and package it as a code-only `DRIG.app`.
The optional private portable mode embeds your purchased game files and creates a DMG.
Original GRID files are not needed to compile or package the application.
They are needed to open the event menu and drive. This does not convert or run
the original Windows executable.

## Using GRID for Mac

Keep your purchased Feral `GRID.app` in `/Applications` or `~/Applications`.
A code-only DRIG can read it in place. The original 32-bit program does not
need to run. The verified build is Feral 1.0, bundle ID
`com.feralinteractive.grid.gr`, with executable SHA-256
`e49717a8049e84efb8790ef4a7e61a5a49badf57c4fcd96e159bf3ad746ff224`.
Other Mac builds need a separate check of their [parameter layout](SETTINGS.md#4-bp01-df01-and-cd01-from-the-users-gridexe).

To check a copy without opening a game window, run:

```sh
/Applications/DRIG.app/Contents/MacOS/DRIG --check-game-copy "/Applications/GRID.app"
/Applications/DRIG.app/Contents/MacOS/DRIG --game-root "/Applications/GRID.app" --list-tracks
```

If you have more than one edition, pass `--game-root "/Applications/GRID.app"`
to select the Mac one for a launch, including in a private app with embedded
Windows data. The engine also accepts the path in `[game] root` in `settings.ini`
when the launcher does not supply an explicit game folder. Keep the bundle
intact. DRIG reads assets from `Contents/Resources/Data` and physics parameters
from `Contents/MacOS/GRID`. A detached copy of Data alone lacks those parameters.

## Prerequisites and build

### One-click rebuild from fresh main

On the owner's Mac, double-click **Rebuild GRID.command** in the checkout root.
It fetches `origin/main`, freezes its exact revision in a temporary detached
clone, builds the native release and packages a new private portable DMG with
the resources from `/Applications/DRIG.app/Contents/Resources/Grid` and the
DRIG icon. It does not switch, reset or stash the current branch, install over
a running game, publish a release, or alter the original game folder.

To build from the Mac edition even when DRIG already contains Windows data,
pass `--game-root "/Applications/GRID.app"`. The selected engine revision
must support the Mac edition.

Results appear in `local/macos-rebuilds/<time>-<revision>-<unique-id>/`:
the DMG, SHA-256 sidecar, `build.json` provenance/status and `build.log`.
Each run uses a new directory; previous successful builds remain available.
Temporary sources, app staging and compilation artifacts are removed after
success or failure. A failed run retains diagnostics and removes its partial
image. First compilation may take several minutes.

```sh
python3 -I tools/rebuild_macos.py --dry-run
python3 -I tools/rebuild_macos.py
python3 -I tools/rebuild_macos.py --code-only
python3 -I tools/rebuild_macos.py --code-only --release-tag v0.1.1
python3 -I tools/rebuild_macos.py --game-root "/absolute/path/to/Grid"
python3 -I tools/rebuild_macos.py --game-root "/Applications/GRID.app"
python3 -I tools/rebuild_macos.py --keep-cache
```

`--dry-run` fetches and checks the current main/toolchain/resources/free space
without compiling. `--code-only` builds the player executable with
`--no-default-features --features names` and omits original game data. For a coordinated release,
`--release-tag vX.Y.Z` fetches and builds that tag, checks the player version,
and names the image `DRIG-vX.Y.Z-macos-<arch>.dmg`. Use the same tag as the
other platforms. `--keep-cache` retains
`local/macos-build-cache/target` to speed later builds; omit it for automatic
cleanup. For checkout paths with spaces, Cargo intermediates go in a
space-free location under the system temporary directory so SDL3 can link.
Both modes are local only. A lock prevents two instances of this
rebuild script from compiling at the same time. If main pins a Rust version not
installed on this Mac, the error prints the required rustup installation command.
Packaging uses the maintained local helper/icon and the frozen main revision's
engine, project license and font license; `build.json` records the engine source.

The installed app is used when it contains the required GRID files. The script
then falls back to `local/macos-portable/source/Grid.reference`,
`local/macos-portable/source/Grid`, the folder recorded in the legacy
Application Support `game-root.txt`, `/Applications/GRID.app` and
`~/Applications/GRID.app`. Use `--game-root` to override that search. If your private
`DRIG.app` is in another location, pass its `Contents/Resources/Grid` folder.

### Manual build

- Xcode Command Line Tools (`xcode-select --install` if absent).
- CMake for building the bundled SDL3 gamepad library (`brew install cmake` if absent).
- Rust 1.99.0, as pinned in `rust-toolchain.toml`; Python 3 for packaging.
- A native Rust compiler: `aarch64-apple-darwin` for Apple Silicon or
  `x86_64-apple-darwin` for Intel. Leave Cargo's `build.target` and
  `CARGO_BUILD_TARGET` unset for this helper.

From the repository root:

```sh
python3 -I tools/build_macos.py
```

The helper runs `cargo build --release --locked -p grid-app --bin grid-app`,
checks that the executable contains the host architecture, and creates
`target/release/DRIG.app` (or under Cargo's configured target directory).
`--no-build` packages an existing native release binary. The first build
downloads and compiles Bevy and can take a while. Build only one Cargo job
at a time. The Windows seed, build lock and pre-push PowerShell scripts refer
to the Windows machine's build directories; they are not macOS prerequisites.
The Windows-only linker setting in `.cargo/config.toml` does not affect macOS.

The bundle is ad-hoc signed for local use; no paid Apple developer account is
needed. It is not a notarized distribution build or a universal Intel/ARM app.
Fonts and shaders are embedded in the engine; by default no original assets are bundled.

### Game Mode

The package declares the game category and Game Mode for macOS Sonoma and Sequoia
(`GCSupportsGameMode`) and macOS Tahoe and later (`LSSupportsGameMode`).

Open the app in Finder or with `open -a /path/to/DRIG.app`, then use native fullscreen.
On Sonoma and Sequoia, the system's Game menu shows whether Game Mode is on.
Rebuild the bundle when its running instance has exited.
The packaging helper includes `crates/grid-app/assets/macos/DRIG.icns` as the
application icon when present; its generated source image is `DRIG.png` beside it.

The public code-only app reuses a saved selection. With GRID.app in Applications,
it can start through engine discovery (Steam first). Otherwise choose **Mac app**
for a Feral bundle or **Windows folder** for a PC installation. The launcher saves
a manual selection in `game-root.txt` in the user data directory.
Remove `game-root.txt` to select a different folder next time.
Explicit command-line launches keep their arguments and do not open the picker.
No original game files are copied into a code-only app.

## Private portable app and DMG

To embed your purchased Windows or Mac GRID installation and create a compressed disk
image, use a fresh output directory under the repository's ignored `local/`:

```sh
python3 -I tools/build_macos.py \
  --game-root "/absolute/path/to/Grid" \
  --output-dir local/macos-private/stage \
  --dmg local/macos-private/GRID-macos.dmg
```

`--no-build` can reuse a release binary you have just built. For Mac data use
`--game-root "/Applications/GRID.app"`. The packager copies the Data directory
and parameter image into `Contents/Resources/Grid`, preserving their relative
paths and omitting the original frameworks and launcher. For Windows it copies
the full game folder including `grid.exe`. Use an APFS workspace for this packaging path. Existing private
bundles and DMGs are not overwritten; choose a fresh destination for a new build.

The launcher discovers the embedded game relative to itself, so moving the app
does not depend on the source folder, Steam, Rust or this checkout.
Open the image and drag `DRIG.app` to Applications
or another local folder, then double-click it. This is a private build containing
proprietary game resources: do not upload the image or application to GitHub.

Settings, saves and caches go in `DRIG-data` next to the app, or in
`~/Library/Application Support/GRID Reassembly/` when the adjacent folder is
not writable. Each Finder launch writes its own run log under `playtest/`,
`drig-<UTC timestamp>-<12-digit commit>.log` (`.2.log`, … for two launches in
the same second); the 10 newest are kept. The engine writes it, as on Windows
and Linux (docs/SETTINGS.md section 6, "Run logs"); the launcher redirects
nothing. With an app installed in Applications, look in
`/Applications/DRIG-data/playtest/`. Earlier player builds used `drig.log` and
`drig.previous.log` in the data directory, and the F916 launcher wrote
`drig-<timestamp>-<commit>.<random suffix>` files without a limit; those are
left as they are.

Copy older settings, records and replays from Application Support with the app
closed, or pass `--data-dir` to choose the old location from the command line.
Launches with explicit flags keep their console output and get the same data
folder, unless they pass `--data-dir` themselves. `GRID_DATA_DIR` overrides
the data location. `build.json` inside Resources
records the source revision, architecture and whether game data is embedded.

The DMG contains the complete app and a shortcut to Applications. Its checksum
is verified after creation. Signing is local/ad-hoc; this is not an Apple-notarized
release and it is not a combined Intel/Apple Silicon build.

## Checks before downloading the game

```sh
target/release/grid-app --help
```

This checks executable startup and argument parsing without opening a window.
Compilation and this check do not verify Metal rendering, audio, gamepad input,
physics parity, or performance. Real menu and race checks require the game data.

## Using a Windows copy

Keep the complete Steam or GOG installation including `grid.exe` outside Git.
For a first run with a manually copied folder, supply its absolute path:

```sh
target/release/grid-app --game-root "/absolute/path/to/Grid"
```

## Capturing a log of frame dips

The frame-rate overlay's log (`[osd] fps = on`) names the render stage of the
worst frame of every second. `GRID_PIPELINE_TRACE=1` also adds one
`pipeline_new` line per pipeline (shader variant) built during play, without
changing the picture. Only the developer build reads it: the default
`tools/rebuild_macos.py` build. A `--code-only` or `--release-tag` player build
(`--no-default-features`) ignores every `GRID_*` diagnostic switch
(docs/SETTINGS.md section 6).

A start from Terminal writes no `playtest/drig-*.log`: the run log is created
only when the output goes nowhere (a Finder start). So redirect the output to a
file yourself. The data folder is the same as for a Finder start (`DRIG-data`
next to the app), as long as the current folder has no `local` subfolder; hence
the `cd ~`:

```sh
cd ~ && GRID_PIPELINE_TRACE=1 /Applications/DRIG.app/Contents/MacOS/DRIG > ~/Desktop/drig-trace-1.log 2>&1
```

(Use the path where `DRIG.app` actually is.) The game window opens as usual;
Terminal stays quiet until the game quits.

1. With the frame-rate overlay on (F9 in the race, or `[osd] fps = on` in
   `DRIG-data/settings.ini`), race as before. Once the race runs, switch camera
   views with Change View, including the interior (cockpit) view, and drive a
   full lap in it.
2. Quit, then run the same command with `drig-trace-2.log` and race the same
   event in the same way. On macOS, Metal keeps compiled shaders between
   launches, so the second run shows which dips repeat.
3. Send `~/Desktop/drig-trace-1.log` and `~/Desktop/drig-trace-2.log`.

`py -I tools/frame_dips.py LOG` lists the worst windows of such a log with their
render stage and the pipelines built after the warm-up, by camera view.

## Validation on 26 October 2026

On Apple Silicon, macOS 15.7.7 (24G720), Rust/Cargo 1.99.0 and Python 3.12.5:

- The unmodified engine at `5deae45dca29` built with
  `cargo build --release --locked -p grid-app` in 4 minutes 13 seconds.
- The result is a native arm64 Mach-O executable. Its dynamic dependencies
  resolve to system libraries/frameworks, including Metal; no Homebrew dylib
  is linked. `grid-app --help` exited successfully.
- Both packaging modes passed; `codesign --verify --deep --strict` accepted
  the bundle. The launcher passed `sh -n`, and its plist points to that launcher.
- The bundled binary's `--menu` supervisor started its child, which exited
  with the expected missing-Steam-installation error. No window or race was
  opened. Finder double-click launching is still unverified.

The engine needed no Windows/ARM source changes for this compilation.
Intel macOS builds, actual Metal rendering, audio, input, numerical fidelity
and frame rate remain untested.

## Frame traces of v0.1.1 on 2 December 2026

The owner traced v0.1.1 (381f39d9) three times on the M4 with its 120 Hz ProMotion display: Donington first, cold, then Istanbul twice. The logs are compared with the 82c88068 traces of 27 November by
`py -I tools/trace_compare.py LOG...`. The log stays owner-private; the full numbers and verdicts are in
log entry F1111.

- The median is 60 FPS on both tracks, and the slowest one-second window is 28-30 FPS.
- At Donington, frames of 20 ms or more fell from 14 % to 2.3 %. At Istanbul they rose from 6 % to 10-13 %.
- New rare hitches of 84-350 ms appear in render encode, render prepare, present and the main fixed update. There are 28-42 dip windows per race, against 1-2 before. These hitches are now the main Mac problem.
- The refresh pacer no longer drops to vsync on drawable waits. It still drops after seconds that contain hitches.
- Dynamic resolution no longer moves in the countdown. It still steps down after hitches.
- The Istanbul countdown runs at 53-54 FPS. It is limited by the display wait (vsync), not by the GPU.
- The cold first launch still freezes for up to 6.4 s while loading.

The follow-up (hitch counters, hitch-robust pacer and dynres, pacing a presentation-limited countdown)
is in docs/PERFORMANCE.md "F1111 follow-up: frame hitches, hitch-robust pacing and dynres".
