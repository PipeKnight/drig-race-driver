<div align="center">

<a href="https://github.com/PipeKnight/drig-race-driver"><img src="docs/assets/banner.svg" alt="DRIG banner" width="100%"></a>

# DRIG: an open-source engine for Race Driver: GRID (2008)

**DRIG: an open-source reimplementation of Race Driver: GRID (2008) for modern systems**

[![CI](https://img.shields.io/github/actions/workflow/status/PipeKnight/drig-race-driver/ci.yml?branch=main&style=flat-square&label=CI&logo=githubactions&logoColor=white)](https://github.com/PipeKnight/drig-race-driver/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/PipeKnight/drig-race-driver?include_prereleases&style=flat-square&label=release&color=ff5a1f)](https://github.com/PipeKnight/drig-race-driver/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/PipeKnight/drig-race-driver/total?style=flat-square&label=downloads&color=ffb000)](https://github.com/PipeKnight/drig-race-driver/releases)
[![Stars](https://img.shields.io/github/stars/PipeKnight/drig-race-driver?style=flat-square&color=yellow)](https://github.com/PipeKnight/drig-race-driver/stargazers)
[![License: GPL-3.0-or-later](https://img.shields.io/badge/license-GPL--3.0--or--later-blue?style=flat-square)](LICENSE)
[![Last commit](https://img.shields.io/github/last-commit/PipeKnight/drig-race-driver/main?style=flat-square)](https://github.com/PipeKnight/drig-race-driver/commits/main)
[![Issues](https://img.shields.io/github/issues/PipeKnight/drig-race-driver?style=flat-square)](https://github.com/PipeKnight/drig-race-driver/issues)

<!-- PROGRESS-BADGES: start (decompilation / parity progress, docs/PROGRESS.md) -->
[![Original features working](https://img.shields.io/endpoint?url=https%3A%2F%2Fraw.githubusercontent.com%2FPipeKnight%2Fdrig-race-driver%2Fmain%2Fdocs%2Fprogress%2Fbadge-features.json)](docs/PROGRESS.md#4-original-features-working)
[![Game code ported](https://img.shields.io/endpoint?url=https%3A%2F%2Fraw.githubusercontent.com%2FPipeKnight%2Fdrig-race-driver%2Fmain%2Fdocs%2Fprogress%2Fbadge-code.json)](docs/PROGRESS.md#1-current-numbers)
[![Game code documented](https://img.shields.io/endpoint?url=https%3A%2F%2Fraw.githubusercontent.com%2FPipeKnight%2Fdrig-race-driver%2Fmain%2Fdocs%2Fprogress%2Fbadge-documented.json)](docs/PROGRESS.md#1-current-numbers)
<!-- PROGRESS-BADGES: end -->

<br>

**[Download](https://github.com/PipeKnight/drig-race-driver/releases/latest)** ·
**[Install](https://github.com/PipeKnight/drig-race-driver#download-and-play)** ·
**[Changelog](https://github.com/PipeKnight/drig-race-driver/releases)** ·
**[Build from source](https://github.com/PipeKnight/drig-race-driver#developers-building-from-source)** ·
**[Screenshots](https://github.com/PipeKnight/drig-race-driver#screenshots)** ·
**[Report an issue](https://github.com/PipeKnight/drig-race-driver/issues)** ·
**[Sponsor](https://github.com/sponsors/PipeKnight)**

</div>

---

DRIG is a reimplementation of Codemasters' Race Driver: GRID (2008) in Rust with the [Bevy](https://bevyengine.org/) engine. The goal is a 1:1 recreation: the same handling, AI, damage, events and menus as the original game, running on a modern, open codebase.

The repository contains **no game assets**. The engine reads tracks, cars, textures, sounds and game data from your own installed copy of GRID, the same way OpenMW uses Morrowind's data files or OpenRCT2 uses RollerCoaster Tycoon 2's.

![Chevrolet Lacetti approaching Redgate at Donington Park with DLAA](docs/assets/screenshots/redgate.jpg)

DRIG supports **NVIDIA DLAA** and **DLSS Super Resolution** on GeForce RTX cards with Vulkan. DLAA smooths edges at the output resolution. DLSS renders fewer pixels and reconstructs the full image. [Compare the modes in motion and see the 1440p benchmarks](#dlaa-and-dlss-in-motion).

Ray tracing is on the [graphics roadmap](docs/GRAPHICS_ADVANCED_RENDERING.md).

Four Dodge Vipers collide on a straight in Washington, D.C. The orange Viper loses both front wheels, rolls over and lands on its rear wheels. DRIG simulates the impacts, body damage and loose wheels.

I captured the scene in 4K with DLAA, Ultra car reflections and Type2 post-processing. My [shot script](docs/assets/screenshots/washington-viper.cine) sets the starting positions, speeds and camera moves.

![Four-car pileup in Washington, D.C. The orange Viper sheds its front wheels and rolls over](docs/assets/screenshots/washington-viper.webp)

[Watch the full crash on YouTube](https://youtu.be/P22SKchm0KU)

## Download and play

Get the [latest release](https://github.com/PipeKnight/drig-race-driver/releases/latest) and download the file for your system:

| System | File |
| --- | --- |
| Windows and RecompLauncher | `DRIG-vX-windows-x86_64.zip` built from this branch includes the program, the NVIDIA runtime for DLAA and DLSS, licence notices and [RecompLauncher](docs/RECOMPLAUNCHER.md) metadata. Extract the entire archive. |
| Windows, single file | `DRIG-vX-windows-x86_64.exe` runs on its own with SMAA. |
| Linux | `DRIG-vX-x86_64.AppImage` (`chmod +x` it and run it; needs FUSE 2, or start it with `--appimage-extract-and-run`) or `DRIG-vX-linux-x86_64.tar.gz` (unpack it and run `drig`) |
| macOS | the DMG, added to the release by the Mac build |
| Android | `DRIG-vX-android-arm64.apk`: experimental arm64 build for Android 12 or newer, signed with the DRIG release key; see [Android](https://github.com/PipeKnight/drig-race-driver#android) |

No game data is included. Use your own Steam or GOG copy of Race Driver: GRID (2008) for PC, or [Feral GRID 1.0 for Mac](docs/MACOS.md#using-grid-for-mac). DRIG checks your Steam libraries first and can also find a registered GOG installation on Windows. To choose GOG when both editions are installed, or to use a manually copied game folder, start DRIG with `--game-root "D:\Games\GRID"` (using your actual path), or set `root` under `[game]` in `DRIG-data/settings.ini`. `--help` lists every player option, and `--career` starts the career.

Put the program in a folder you can write to. DRIG keeps your settings, records, replays and the log in a `DRIG-data` folder next to it. To update, replace the program file; `DRIG-data` stays.

Do you have the downloadable packs of GRID (8 Ball, Prestige or V8 Supercars)? [Put them into one folder and play](docs/PLAY_WITH_DLC.md): no settings and no command line.

The builds are not signed by Microsoft or notarized by Apple, so the system may warn you the first time:

- Windows SmartScreen: click "More info", then "Run anyway".
- macOS Gatekeeper: if it refuses to open the app, open System Settings, Privacy & Security, and click "Open Anyway".

Each release's notes list what was tested on each system. `SHA256SUMS.txt` in the release lets you check your download.

## Status

Early and experimental, but you can already race. What works today:

- **Driving.** The vehicle physics, tyres, suspension, gearbox and driver aids (traction control, stability control, braking assist, automatic or manual gearbox) are ported from the original code.
- **Events.** Circuit races, Time Trial, Drift (Battle, GP, Freestyle), Touge, Demolition Derby, the Le Mans 24 Hours and the championship series (Touring, GT1, GT2, Pro Tuned, Open Wheel, Prestige, Le Mans Series and others). You choose them from the original Race Day menu.
- **AI opponents** that follow the original racing lines, overtaking and drift logic.
- **Damage.** Body contacts, collision damage, wheel detachment, mechanical and handling damage.
- **Audio.** Engine, gear changes, tyres and collisions.
- **Career.** GRID World with its events, fields, payouts, head-to-heads, driver offers, eBay Motors and the Le Mans selection events. Choose GRID World in the main menu. Not on Android yet.
- **Front end.** The Race Day menu, pause menu, HUD, results screens and the options for sound, screen and wheel controls. Every screen fades through the loading screen into the next.
- **Replays and Flashback.** Instant Replay with the race cameras and slow motion, and Flashback to rewind and jump back in. Some replay sounds are still missing.
- **Records.** Time Trial records are saved.
- **Graphics.** The original's lighting, shadows, post-processing, tyre marks, smoke and crowds are rebuilt, with differences that remain. Window or fullscreen, resolution, an automatic render scale that holds the frame rate, and shadow quality are settings and player options.
- **Input.** Keyboard, gamepad and steering wheel.
- **Portable releases.** One download with no installer; your data stays in `DRIG-data` next to the program.
- **Android.** An experimental build with tilt and touch steering and gamepad support.

Expect crashes, physics blow-ups, missing features and visual differences from the original. Fidelity work is tracked in [docs/FIDELITY_BACKLOG.md](docs/FIDELITY_BACKLOG.md). What comes next, in order: [docs/ROADMAP.md](docs/ROADMAP.md).

## Screenshots

These 12 screenshots show DRIG running with data from a purchased copy of GRID. [The gallery script](tools/readme_screenshots.py) captures the game window at 1600×900, including the HUD, and saves each image at 1280×720.

<table>
  <tr>
    <td width="50%" align="center"><a href="docs/assets/screenshots/shibuya.jpg"><img src="docs/assets/screenshots/shibuya.jpg" alt="Shibuya, Tokyo: Chevrolet Lacetti, chase camera" width="100%"></a><br><b>Shibuya, Tokyo</b><br><sub>Chevrolet Lacetti, chase camera</sub></td>
    <td width="50%" align="center"><a href="docs/assets/screenshots/yokohama.jpg"><img src="docs/assets/screenshots/yokohama.jpg" alt="Yokohama Docks: Nissan Silvia, cockpit camera" width="100%"></a><br><b>Yokohama Docks</b><br><sub>Nissan Silvia, cockpit camera</sub></td>
  </tr>
  <tr>
    <td width="50%" align="center"><a href="docs/assets/screenshots/long-beach.jpg"><img src="docs/assets/screenshots/long-beach.jpg" alt="Long Beach: Toyota Supra, chase camera" width="100%"></a><br><b>Long Beach</b><br><sub>Toyota Supra, chase camera</sub></td>
    <td width="50%" align="center"><a href="docs/assets/screenshots/san-francisco.jpg"><img src="docs/assets/screenshots/san-francisco.jpg" alt="San Francisco: BMW 320si, far chase camera" width="100%"></a><br><b>San Francisco</b><br><sub>BMW 320si, far chase camera</sub></td>
  </tr>
  <tr>
    <td width="50%" align="center"><a href="docs/assets/screenshots/spa.jpg"><img src="docs/assets/screenshots/spa.jpg" alt="Spa-Francorchamps: Aston Martin DBR9, chase camera" width="100%"></a><br><b>Spa-Francorchamps</b><br><sub>Aston Martin DBR9, chase camera</sub></td>
    <td width="50%" align="center"><a href="docs/assets/screenshots/milan.jpg"><img src="docs/assets/screenshots/milan.jpg" alt="Milan: Koenigsegg CCX, cockpit camera" width="100%"></a><br><b>Milan</b><br><sub>Koenigsegg CCX, cockpit camera</sub></td>
  </tr>
  <tr>
    <td width="50%" align="center"><a href="docs/assets/screenshots/istanbul.jpg"><img src="docs/assets/screenshots/istanbul.jpg" alt="Istanbul Park: Mazda 787B, chase camera" width="100%"></a><br><b>Istanbul Park</b><br><sub>Mazda 787B, chase camera</sub></td>
    <td width="50%" align="center"><a href="docs/assets/screenshots/haruna.jpg"><img src="docs/assets/screenshots/haruna.jpg" alt="Haruna, Midnight Touge (night): Chevrolet Lacetti, chase camera" width="100%"></a><br><b>Haruna, Midnight Touge (night)</b><br><sub>Chevrolet Lacetti, chase camera</sub></td>
  </tr>
  <tr>
    <td width="50%" align="center"><a href="docs/assets/screenshots/donington.jpg"><img src="docs/assets/screenshots/donington.jpg" alt="Donington Park, Open Wheel: Dallara F3, chase camera" width="100%"></a><br><b>Donington Park, Open Wheel</b><br><sub>Dallara F3, chase camera</sub></td>
    <td width="50%" align="center"><a href="docs/assets/screenshots/detroit-derby.jpg"><img src="docs/assets/screenshots/detroit-derby.jpg" alt="Detroit Demolition Derby: stock car, far chase camera" width="100%"></a><br><b>Detroit Demolition Derby</b><br><sub>stock car, far chase camera</sub></td>
  </tr>
  <tr>
    <td width="50%" align="center"><a href="docs/assets/screenshots/le-mans.jpg"><img src="docs/assets/screenshots/le-mans.jpg" alt="Le Mans 24 Hours: Aston Martin DBR9, cockpit camera" width="100%"></a><br><b>Le Mans 24 Hours</b><br><sub>Aston Martin DBR9, cockpit camera</sub></td>
    <td width="50%" align="center"><a href="docs/assets/screenshots/menu.jpg"><img src="docs/assets/screenshots/menu.jpg" alt="Race Day event menu: Chevrolet Lacetti at Donington Park" width="100%"></a><br><b>Race Day event menu</b><br><sub>Chevrolet Lacetti at Donington Park</sub></td>
  </tr>
</table>

## DLAA and DLSS in motion

**Auto** selects **DLAA** for races on compatible GeForce RTX cards and **SMAA** otherwise. On Windows, extract the full ZIP and keep `nvngx_dlss.dll` beside the EXE. Older packages may lack this file.

In **Video → Anti-aliasing**, you can override Auto with **SMAA**, **DLAA** or one of four DLSS presets (Quality, Balanced, Performance or Ultra Performance). Leave **Multisampling** enabled in Advanced Settings. The change takes effect at the next race.

Watch the grandstand railings and the roof antenna as the Lacetti turns into Redgate at Donington Park. The lower strip shows the asphalt beside the car. Both clips show matching frames from the same drive, rendered at 3840×2160 in each mode. The crops play at half speed without resizing.

**SMAA and DLAA** both render at 4K. With DLAA the railings shimmer less and the road texture looks smoother in motion.

![SMAA on the left and DLAA on the right, with matching views of the grandstand, roof antenna and road](docs/assets/screenshots/donington-dlaa.webp)

**DLSS Quality** reconstructs 4K from 2560×1440. Follow the REMUS lettering on the rear window. DLSS now tracks the motion of the glass as the car turns. DRIG draws the antenna at 4K after reconstruction so earlier positions no longer trail it through the turn.

![SMAA on the left and DLSS Quality on the right showing the antenna, REMUS lettering and asphalt at Donington Park](docs/assets/screenshots/donington-dlss-quality.webp)

## Anti-aliasing and DLSS performance at 1440p

**Original** updates reflections on the cars as they move. It is the default on this RTX 4070. **Static** captures the sky once when the track loads. Switching from Static to Original reduced average FPS by **8–16%** across these tests. With Original, DLAA and DLSS Quality averaged within 4 FPS of each other in every scene.

Each cell shows **average FPS** and **1% low** in parentheses. Higher is better for both.

| Scenario | SMAA<br>Static | SMAA<br>Original | DLAA<br>Static | DLAA<br>Original | DLSS Quality<br>Static | DLSS Quality<br>Original |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Donington Park, two turns | 156.11<br>(118.53 1% low) | 133.63<br>(102.34 1% low) | 145.94<br>(90.35 1% low) | 129.61<br>(95.85 1% low) | 155.30<br>(118.77 1% low) | 130.45<br>(96.30 1% low) |
| Detroit, fence and smoke | 127.65<br>(92.84 1% low) | 117.53<br>(82.99 1% low) | 141.09<br>(91.27 1% low) | 125.70<br>(86.58 1% low) | 153.20<br>(110.99 1% low) | 129.18<br>(98.05 1% low) |
| Shibuya, BMW and smoke | 121.07<br>(81.54 1% low) | 105.42<br>(82.04 1% low) | 132.13<br>(98.69 1% low) | 111.02<br>(75.58 1% low) | 135.32<br>(102.80 1% low) | 113.80<br>(84.26 1% low) |
| Shibuya, BMW and smoke (repeat) | 122.93<br>(87.42 1% low) | 103.60<br>(73.55 1% low) | 130.52<br>(87.08 1% low) | 111.59<br>(84.03 1% low) | 133.18<br>(94.62 1% low) | 111.89<br>(85.60 1% low) |

I ran each combination twice at 2560×1440 with the Enhanced profile, Vulkan, VSync off and frame pacing off. I compared the same driving intervals and calculated 1% low from the mean frame time of the slowest 1% of frames. Both sets of Shibuya runs used the same motion blur settings. The two runs differed by up to 42% in 1% low, so small differences there mean little.

Tested with v0.1.5 on 31 December 2026 with an Intel Core i7-12700, GeForce RTX 4070 (12 GB), 32 GB RAM, Windows 11 Pro build 26320, NVIDIA driver 621.47 and DLSS SDK 310.5.3. [Benchmark method, repeat spread and internal resolutions](docs/GRAPHICS_DLSS_QUALITY.md#rtx-4070-at-25601440)

## SMAA and MetalFX performance on Apple M4

I tested all three modes in fullscreen with a fixed **1512×945** 3D view and **3024×1890** output. Each cell shows **average FPS** and **1% low** in parentheses. MetalFX Spatial led in average FPS in every scene. With Static reflections, MetalFX Temporal averaged **62.75–72.34 FPS**.

| Scenario | SMAA<br>Static | SMAA<br>Original | MetalFX Spatial<br>Static | MetalFX Spatial<br>Original | MetalFX Temporal<br>Static | MetalFX Temporal<br>Original |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Donington Park, two turns | 66.85<br>(45.26 1% low) | 56.67<br>(39.65 1% low) | 99.43<br>(72.06 1% low) | 82.38<br>(51.04 1% low) | 72.34<br>(51.42 1% low) | 63.77<br>(44.32 1% low) |
| Detroit, fence and smoke | 47.83<br>(38.68 1% low) | 41.66<br>(31.68 1% low) | 84.67<br>(60.76 1% low) | 70.39<br>(44.30 1% low) | 63.83<br>(48.12 1% low) | 56.54<br>(43.89 1% low) |
| Shibuya, BMW and smoke | 45.74<br>(34.28 1% low) | 41.06<br>(32.12 1% low) | 84.61<br>(49.95 1% low) | 69.34<br>(48.02 1% low) | 62.75<br>(49.46 1% low) | 54.71<br>(28.58 1% low) |
| Shibuya, BMW and smoke (repeat) | 45.85<br>(34.78 1% low) | 40.95<br>(32.09 1% low) | 82.57<br>(48.85 1% low) | 69.17<br>(43.50 1% low) | 63.24<br>(50.48 1% low) | 54.33<br>(27.98 1% low) |

SMAA uses bilinear upscaling here. All three modes now reuse filtered sky lighting. The Windows table above uses different render sizes and an earlier Shibuya driving script.

I ran each combination twice on 25 December 2026 with a MacBook Pro (Apple M4, 10 GPU cores, 32 GB), macOS 15.7.7 and [DRIG `81ff2e17`](https://github.com/PipeKnight/drig-race-driver/commit/81ff2e17ce84521756f85e02b8b8e00adf1501b5). I used Metal and Enhanced graphics with dynamic resolution, VSync and frame pacing off. [Fullscreen benchmark method and repeatability](docs/GRAPHICS_AA_BENCHMARK.md#mac-fullscreen-at-fixed-half-resolution)

## What you need

- A legally purchased copy of **Race Driver: GRID** (2008) for PC (Steam or GOG) or Mac (Feral 1.0).
- One of:
  - Windows 10 or 11 with a reasonably modern GPU;
  - Linux on x86_64 with glibc 2.35 or newer (Ubuntu 22.04, Debian 12, SteamOS 3 or newer) and a working Vulkan driver. So far it was tested only in WSLg on Windows 11, not on native Linux hardware;
  - macOS on Apple Silicon;
  - an arm64 phone with Android 12 or newer (experimental, see [Android](https://github.com/PipeKnight/drig-race-driver#android)).

DRIG draws through [wgpu](https://wgpu.rs/), Bevy's graphics layer, which picks the API for your system:

| Platform | Graphics API |
| --- | --- |
| Windows x64 | Vulkan; DirectX 12 when no suitable Vulkan GPU is found |
| Linux x64 | Vulkan |
| macOS (Apple Silicon) | Metal |
| Android arm64 | Vulkan |

## Building and running

### Players

Download the release program and start it, as described in [Download and play](https://github.com/PipeKnight/drig-race-driver#download-and-play). You do not need Rust or any build tools.

### Developers: building from source

You need Rust 1.99.0 (pinned in `rust-toolchain.toml`). The first build compiles Bevy and takes a while.

```
cargo build --release -p grid-app
```

This developer build includes the diagnostic tools (the `dev-tools` feature): `--help-dev` lists the developer options, and the `[diagnostics]` settings section is read ([settings](docs/SETTINGS.md), "Player build and developer build"). The release program is the player build, without them:

```
cargo build --release -p grid-app --no-default-features
```

Then double-click **launchers/Play GRID.cmd** and pick an event in the Race Day menu ([event menu](docs/EVENT_MENU.md)). The other `launchers/Play GRID *.cmd` launchers start one event directly, for example `launchers/Play GRID Le Mans 24 Hours.cmd` or `launchers/Play GRID Drift Battle.cmd`.

You can also run the executable directly:

```
target\release\grid-app.exe --settings settings\race.ini
```

To override automatic game discovery, set `[game] root` in `local\settings.ini` or pass `--game-root PATH` ([settings](docs/SETTINGS.md)).

### Controls

| Key | Action |
| --- | --- |
| Up / W | Throttle |
| Down / S | Brake; hold near rest to reverse |
| Left / A, Right / D | Steer |
| Space | Handbrake |
| X / Z | Gear up / down (manual gearbox) |
| Escape / P | Pause menu |
| R | Restart the event |

More detail, including gamepad, wheel and driver-aid settings: [docs/TRY_THE_PROTOTYPE.md](docs/TRY_THE_PROTOTYPE.md) and [docs/DRIVER_AIDS.md](docs/DRIVER_AIDS.md).

### Mods

Files placed in a `mods` folder next to your settings (one subfolder per mod, holding files under the game's own relative paths, for example `cars/lac/livery_00/textures_high/lac_tex_high_00.pssg`) are used instead of the installed game's files. A mod whose folder holds a `drig-mod.ini` with `liveries = extra` adds its car liveries as extra choices in the event menu and keeps the originals. DRIG only reads what you put there; it does not download or point to mods. Layout, priority and per-platform folders: [docs/MODS.md](docs/MODS.md).

### Android

The Android build is experimental. It runs the same program on arm64 phones (Android 12+), using game files you import from your own Steam or supported GOG copy. See [docs/ANDROID.md](docs/ANDROID.md). From v0.1.1 the release carries a signed APK: copy your GRID folder to the phone (for example to `Documents/GRID`), install the APK, start DRIG and choose that folder; the app copies the files it needs (about 830 MB) once. A newer release APK installs over the old one and keeps the imported files.

### macOS

Native build and local `.app` packaging: `python3 -I tools/build_macos.py`.
I tested the original Mac edition with Feral GRID 1.0. Keep `GRID.app` in
`/Applications` or pass `--game-root "/path/to/GRID.app"`. Windows game folders
are also supported. See [docs/MACOS.md](docs/MACOS.md) for setup and validation limits.

## Reporting bugs and testing

I welcome test reports from any system. Play a few events and tell me what breaks, what feels different from the original and how fast it runs. Open an [issue](https://github.com/PipeKnight/drig-race-driver/issues) and attach:

- the run log: every start writes a new file `DRIG-data/playtest/drig-<UTC time>-<revision>.log` (the newest is the last run; the 10 newest are kept). On Android it is `Download/GRID-Reassembly/log-<UTC time>-<revision>.txt`. Builds up to v0.1.0 wrote `DRIG-data/drig.log` and `drig.previous.log` instead;
- your GPU, CPU, graphics driver version and resolution;
- the event, track and car, and what you did just before the problem.

For detailed diagnostics, build the developer version from source ([Developers](https://github.com/PipeKnight/drig-race-driver#developers-building-from-source)) and run it with `--help-dev` to see its options.

## Support DRIG

DRIG is free and open source. If you would like to help it along, you can sponsor its development on [GitHub Sponsors](https://github.com/sponsors/PipeKnight), monthly or once. Sponsorship helps cover development tools and leaves more time for testing builds, tracking down bugs and improving race performance. It comes with no rewards, early access or release dates; every build stays free for everyone.

Trying a build and reporting what happened ([Reporting bugs and testing](https://github.com/PipeKnight/drig-race-driver#reporting-bugs-and-testing)) helps just as much. Thank you.

## How it is made

The original `grid.exe` is studied with Ghidra and other reverse-engineering tools. Its behaviour is then written again in Rust and checked against the original: recorded driving, AI and audio traces, plus bit-exact comparisons of individual routines. The port does not reuse original code or bundle original data.

Research notes for each subsystem live in [docs/](docs/). The current state is [PROJECT_LOG.md](PROJECT_LOG.md); the running record of findings, decisions and verification is one file per entry in [log/](log/INDEX.md).

## Documentation

| Topic | Where |
| --- | --- |
| Settings, data folder and command-line options | [docs/SETTINGS.md](docs/SETTINGS.md) |
| Event menu (Race Day) and career screen | [docs/EVENT_MENU.md](docs/EVENT_MENU.md), [docs/CAREER_SCREEN.md](docs/CAREER_SCREEN.md) |
| Trying the prototype: controls, wheels, pads, driver aids | [docs/TRY_THE_PROTOTYPE.md](docs/TRY_THE_PROTOTYPE.md), [docs/DRIVER_AIDS.md](docs/DRIVER_AIDS.md) |
| Android, macOS, Linux | [docs/ANDROID.md](docs/ANDROID.md), [docs/MACOS.md](docs/MACOS.md), [docs/LINUX.md](docs/LINUX.md) |
| Rendering and performance | [docs/PERFORMANCE.md](docs/PERFORMANCE.md) |
| Roadmap and fidelity backlog | [docs/ROADMAP.md](docs/ROADMAP.md), [docs/FIDELITY_BACKLOG.md](docs/FIDELITY_BACKLOG.md) |
| Toolchain, builds and git hooks | [docs/TOOLCHAIN.md](docs/TOOLCHAIN.md) |
| Reverse-engineering notes | [docs/re/README.md](docs/re/README.md) |
| Index of every research note | [docs/INDEX.md](docs/INDEX.md) |
| Project state and log | [PROJECT_LOG.md](PROJECT_LOG.md), [log/INDEX.md](log/INDEX.md) |

## Repository layout

| Path | Contents |
| --- | --- |
| `crates/grid-formats` | Readers for GRID's file formats (PSSG models and textures, databases, audio banks and more) |
| `crates/grid-world` | Simulation: physics, tyres, collisions, damage, AI |
| `crates/grid-app` | The game itself: Bevy rendering, menus, HUD, audio, input, Android |
| `crates/grid-tools` | Inspection and comparison command-line tools |
| `crates/grid-probes` | One-off research probes (built only on request) |
| `tools/` | Research and diagnostic scripts |
| `docs/` | Research notes and design documents |
| `local/` | Your machine's private files: extracted data, captures, logs. Ignored by Git and never published |

## Contributing

Forks, bug reports and pull requests are welcome. DRIG is written with the help of AI coding agents; their working rules are in [AGENTS.md](AGENTS.md). Never commit original game files, extracted assets or memory dumps.

After cloning, install the git hooks once: `py -I tools/hooks/install.py` (or `python3 tools/hooks/install.py`). On every commit they refuse game files, binaries, large files, conflict markers, broken Markdown links and scripts that do not parse ([docs/TOOLCHAIN.md](docs/TOOLCHAIN.md), "Git hooks").

## Progress

How close is DRIG to the original game? The first figure answers that for a player, the others for
people who follow the research. They are measured after every release;
[docs/PROGRESS.md](docs/PROGRESS.md) says how and keeps the history.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/progress/progress-dark.svg">
  <img alt="DRIG progress: the current figures and their history" src="docs/progress/progress-light.svg">
</picture>

<!-- progress:readme -->
| Measured on 2026-12-31 | Now | Since v0.1.4, in points |
|---|---:|---:|
| **Original features working**: 184 of 240 work, 34 partly | **83.8%** | +8.4 |
| Original game code studied | 42.0% | +2.1 |
| Original game code rewritten in Rust | 24.2% | +2.0 |
| of which checked against the original | 7.0% | +0.5 |
| Engine library rebuilt byte for byte | 5.7% | 0 |
<!-- /progress:readme -->

- **Original features working** is a checklist of what a player of the original meets: tracks, cars,
  race formats, career, menus, HUD, driving, opponents, damage, look, sound, cameras and multiplayer.
  Every item names the log entry that proves its state; what works only partly counts half.
  [The list](docs/progress/features.tsv)
- **Original game code** is the part of the original executable that is the game itself (counted by
  size). Code that Bevy and the Rust readers replace (renderer, platform layer, file I/O) and
  third-party libraries are counted separately and left out.
- **Engine library rebuilt byte for byte** is a side study of the original's Neon library (3,959
  functions, about 1 MB, [report and scope](docs/re/OBJDIFF_PILOT.md#published-report)): hand-written
  C++ is built with the original compiler and compared with the original bytes. It does not cover the
  whole executable, and DRIG does not use this code.

How big is DRIG itself? The picture counts lines of Rust since the first day, without blank lines,
comments and third-party libraries. It shows the size of the project, not how close it is to the
original.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/progress/code-dark.svg">
  <img alt="Lines of DRIG's own Rust code since October 2026, with the releases" src="docs/progress/code-light.svg">
</picture>

<details>
<summary>Which features work, group by group</summary>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/progress/features-dark.svg">
  <img alt="The original's features by group: working, partly working, missing" src="docs/progress/features-light.svg">
</picture>

</details>

## Fidelity backlog progress

The [Fidelity Backlog](docs/FIDELITY_BACKLOG.md) tracks known discrepancies and related tasks.
[GitHub Actions](https://github.com/PipeKnight/drig-race-driver/actions/workflows/fidelity-progress.yml)
reports open and closed items and publishes a JSON report for each run. Rows are added as
discrepancies are found, so the counts are no completion measure; game parity is measured in
[docs/PROGRESS.md](docs/PROGRESS.md).

## Fixed gameplay scenarios

[GitHub Actions](https://github.com/PipeKnight/drig-race-driver/actions/workflows/scenario-progress.yml)
runs the [versioned scenario suite](tools/scenario_progress.py) and publishes a per-commit summary
and a JSON report. Suite v1 covers lap timing and race classification, flashbacks, drift scoring
and career rules, and reserves two headless driving scenarios that still need automated checks.
Its verified percentage is the share of the fixed scenario list that passed. CI has no game data,
so its score is capped at 6 of 12; the [progress page](docs/PROGRESS.md) also records the last
local run with game data.
It measures headless behavior within that suite. Binary matching, graphics, audio and full races
in the interactive app are outside its scope.

CI runs the scenarios that need no original files. To include scenarios that use the original
career tables and drift settings, run locally with your copy of the game:

```sh
python3 -I tools/scenario_progress.py --game-root "/path/to/GRID" --json scenario-progress.json
```

The report keeps passed, failed and not-run scenarios in the denominator. Changing scenario
membership, inputs or success criteria requires a new suite version so results remain comparable.

## Featured in

1. [AI Rebuilds](https://ai-rebuilds.com/#drig)
2. [AndroGaming](https://androgaming.com/race-driver-grid-2008-an-open-source-engine-with-android-support/)
3. [AppImage Catalog](https://appimage.github.io/drig-race-driver/)
4. [Awesome Decomp Games](https://github.com/SubmitGame/awesome-decomp-games#engine-remakes--reimplementations)
5. [Awesome Decomp Games RU](https://github.com/justxor/awesome-decomp-games-ru/blob/main/catalog/remeyki-dvizhkov.md)
6. [Awesome Game Decompilations](https://github.com/CharlotteCross1998/awesome-game-decompilations#pc--computer)
7. [Awesome Game Remakes](https://github.com/radek-sprta/awesome-game-remakes#racing)
8. [Awesome Open Source Games (djeada)](https://github.com/djeada/awesome-open-source-games-list#%EF%B8%8F-classic-reimplementations--source-ports)
9. [Awesome Open Source Games (michelpereira)](https://github.com/michelpereira/awesome-open-source-games#racing-1)
10. [Awesome Open Source Games (smshahbaj)](https://github.com/smshahbaj/awesome-open-source-games)
11. [Awesome REA (yibie)](https://github.com/yibie/awesome-rea#static-recompilation--native-ports)
12. [Awesome Rebuilt Games](https://github.com/no7z/awesome-rebuilt-games/blob/main/games/drig-race-driver.md)
13. [AwesomeREA.org](https://awesomerea.org/resources/drig-race-driver-grid-case/)
14. [ByteMatch](https://bytematch.dev/PipeKnight/drig-race-driver)
15. [decmp.dev](https://decmp.dev/PipeKnight/drig-race-driver)
16. [decompilati.onl](https://decompilati.onl/projects/race-driver-grid-drig)
17. [DroidPorts](https://droidports.com/games/race-driver-grid/)
18. [EmuNews](https://www.emunews.fr/emulators/race-driver-grid-drig-race-driver.html)
19. [Game Decompilations](https://github.com/SamidyFR/Game-Decompilations)
20. [Gameport](https://gameport.games/projects/github-com-pipeknight-drig-race-driver)
21. [GameWave Ports](https://gamewave.digital/biblioteca/ports/community-drig-race-driver-grid-2008-fdefb8e1)
22. [Greates Games Decompilations List](https://github.com/Carter54git/Greates-Games-Decompilations-List#pc--dos)
23. [OpenPortsGames](https://openportsgames.com/en/ports/drig-race-driver-grid/)
24. [PlayPorted](https://playported.com/ports/2690-race-driver-grid/)
25. [PortedGames](https://portedgames.com/?q=drig-race-driver) (search result)
26. [Quiver Launcher](https://quiverlauncher.com/apps/race-driver-grid-drig-race-driver)
27. [Recomp](https://recompsoftware.com/p/drig-race-driver/)
28. [Recomp Haven](https://recomphaven.com/games/race-driver-grid/)
29. [recomp.board](https://recomp.fyi/game/race-driver-grid-pc-windows)
30. [recomp.gg](https://recomp.gg/p/drig-race-driver)
31. [Recompendium](https://recompendium.com/en/port/race-driver-grid-drig/)
32. [RecompLauncher](https://recomplauncher.com/game/drig-race-driver)
33. [rvs-everyth.ing](https://rvs-everyth.ing/projects/pipeknight-drig-race-driver/)

<details>
<summary>Pending catalog submissions</summary>

- [Awesome REA (kaixinbaba)](https://github.com/kaixinbaba/awesome-rea/issues/454)
- [Awesome REA Games (HaozheH3)](https://github.com/HaozheH3/awesome-rea-games/pull/5)
- [decomp.fun](https://github.com/PipeKnight/drig-race-driver/blob/main/docs/re/OBJDIFF_PILOT.md#submissions-7-december-2026) (submission recorded, status unconfirmed)
- [Frogress](https://github.com/decompals/frogress/issues/39)
- [Open Source Game Clones](https://github.com/opengaming/osgameclones/pull/5201)
- [Open Source Games (bobeff)](https://github.com/bobeff/open-source-games/pull/164)
- [Open Source Games List (Trilarion)](https://github.com/Trilarion/opensourcegames/issues/517)
- [RemakeList](https://github.com/CharlexH/awesome-remakelist/issues/1)
- [Reverse Engineering Atlas](https://github.com/jammyfu/reverse-engineering-atlas/pull/8)

</details>

## Legal

DRIG is an independent project. It is not affiliated with, endorsed by or connected to Codemasters or Electronic Arts. "Race Driver: GRID" and related names are trademarks of their respective owners. You need your own copy of the original game to play.

New versions of DRIG are distributed under the [GNU General Public License, version 3 or any later version](LICENSE)
(`GPL-3.0-or-later`). Versions already published under Apache 2.0 remain available under those terms.

Third-party code and assets keep their original licenses. Upstream Bevy material is available under
the [MIT](LICENSES/Bevy-MIT.txt) or [Apache 2.0](LICENSES/Apache-2.0.txt) terms. Fira Mono is distributed
under the [SIL Open Font License 1.1](crates/grid-app/assets/fonts/FiraMono-LICENSE).
Films are decoded by a Rust port of the Bink decoder from [FFmpeg](https://ffmpeg.org) (Konstantin Shishkov, Peter Ross, Daniel Verkamp; LGPL-2.1-or-later). It comes from `libavformat/bink.c` and, in `libavcodec`, `bink.c`, `binkdata.h`, `binkdsp.c`, `binkaudio.c` and `wma_freqs.c` at commit `af0e760d`. Changed for DRIG: rewritten in Rust, every read and copy checked; Bink version b, Bink 2 and the Fourier variant of the sound left out. See the [notice](LICENSES/FFmpeg-Bink-LGPL-2.1-NOTICE.txt).
Original GRID game files are supplied separately by the player.

When publishing binaries under GPLv3, provide the corresponding source for that exact build, including
the scripts needed to build and install it, and retain the applicable third-party notices.

Each release ships `DRIG-vX-LICENSES.txt` beside the programs, with the GPL and the notices of the third-party libraries and the font DRIG includes.

The banner in `docs/assets/` is original project artwork. The screenshots and clips show DRIG rendering game data from a purchased copy. They contain no extracted game files.

## Disclaimer

This is AI-assisted slop. I, pipeknight, decide what to build and direct the AI agents that write the code. I spend my sleepless nights testing builds and reporting bugs for the agents to fix. Oh, yeah, and I spend some pocket change on a Claude subscription, ofc. I take ZERO responsibility for this port being unstable. It'll run like shit, that's a guarantee. Feel free to fork this repo or use it as a reference for your future ports. Thank you and have a nice day!
