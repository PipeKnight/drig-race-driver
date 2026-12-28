# Anti-aliasing benchmark on Windows, macOS and Linux

`tools/aa_benchmark.py` measures average FPS and 1% low for every anti-aliasing mode with Static and
Original car reflections, and prints the table of the README. It needs only Python 3.9 or newer and the
installed game. Scenes, modes and sizes are data: `tools/aa_benchmark_scenes.json`.

## Method

- Four scenes drive a fixed script in the game's own window: Donington Park (autopilot, 1800 ticks),
  Detroit derby with fence and smoke (720), Shibuya with a sliding BMW and smoke (900), and the last one
  again as a repeat (it names the default shutter and grade explicitly).
- Every combination runs twice, the second pass in opposite order. `--quick` runs one pass.
- Settings: Enhanced graphics, VSync and frame pacing off, no sound, no frame capture, a fresh data folder per run.
- The game logs every frame (`GRID_PRESENT_TRACE=1`). The first two one-second windows of a drive are left
  out. Only ticks that all runs of a scene have measured count.
- Average FPS is 1000 / mean frame time in ms. 1% low is the same for the slowest 1% of the frames
  (rounded up). Both passes are pooled; the largest gap between the passes is printed.
- All runs of a scene must end with the same car position and velocity. Otherwise the scene fails.
- A run is thrown away and repeated, three times at most, when the window lost the focus or has the wrong
  size, when a compiler or another copy of the game was running, when an NVIDIA card was busy before the
  start (above 20 %), or when other programs used more than 10 % of the processor before the start or on
  average during the drive. On a Mac also on battery or in Low Power Mode. Work of other programs on the
  graphics card during a drive is not measured.
- The tool looks at the processor time of every process once a second. Not counted as other programs: the
  game and the tool with everything they start, the shells around the tool, and the system programs that
  work because of the game (`companions` in the scene file: window manager, graphics driver, kernel).
  Every rejection and every wait names the three programs with the most processor time. `result.json`
  keeps them for a good run, `rejected.json` for a thrown away one, and `summary.json` lists all rejections.
- A scene that other programs disturb is put off, and the next one goes on. With other scenes left the tool
  waits up to 2 minutes for a quiet machine, for the last one up to 20 (`--patience MINUTES`). It gives a
  scene up after four rounds; finished runs are kept.
- A game without a first frame for 150 s, or without a new one for 60 s after that, is ended and started again.
  On Windows the stacks of its threads are saved as `hang.dmp` in the run's folder first.
- When the average FPS of the two passes differs by more than 3 %, both passes of that combination are
  measured again, once. If they still differ, the run ends with `DISTURBED, do not publish`.
- A mode that did not really run (DLSS missing, MetalFX fell back, another reflection level) fails the scene.
- A smoke scene without tyre smoke fails, and so does a drive that ends early. The tool names the reason:
  the car is out of the race, it stands still, or the game was too slow.

The intervals contain the cost of the trace and say nothing about display latency.

## Scene changes

- 25 December 2026, both Shibuya scenes: steering -0.075 became -0.058. On main `0c0a97c52` the BMW at
  -0.075 hits a wall at tick 600, loses its rear wheel and is out of the race at tick 604 of 900. On
  21 December the same hit had left that wheel at 0.81 of 1.0 damage. At -0.058 the car grazes the wall
  with a visible dent and smoking tyres, and reaches tick 900; so does every tested value from -0.050 to -0.068. The Shibuya
  figures of 21 December show another drive and cannot be compared with later ones.

## Windowed modes

| System | Mode | 3D view at 2560x1440 | Settings |
| --- | --- | --- | --- |
| all | SMAA | 2560x1440 | `--aa smaa`, `render_height = native` |
| Windows, Linux | DLAA | 2560x1440 | `--aa dlaa` |
| Windows, Linux | DLSS Quality | 1707x960 | `--aa dlss-quality` |
| macOS | MetalFX Spatial | 1707x960 | `metalfx = spatial`, `render_height = 960` |
| macOS | MetalFX Temporal | 1707x960 | `metalfx = temporal`, `render_height = 960` |
| macOS, second size only | MetalFX Temporal, Auto height | changes while driving | `metalfx = temporal`, `render_height = auto` |

MetalFX has no fixed quality steps in DRIG: the player sets the height of the 3D view
([SETTINGS.md](SETTINGS.md)). Two thirds is the scale of DLSS Quality, so these columns compare best.
Auto with Temporal is what a new Mac player gets; its 3D view moves between 945 and 1440 rows with the
frame time, and `summary.json` holds the mean (`mean_rows`). It shows what the player sees, not the cost
of a fixed amount of work. A new Mac player also gets Static reflections and VSync with pacing.
DLSS exists only on NVIDIA cards.

## Output sizes

- `1440p`: 2560x1440 real pixels everywhere. `--resolution` asks for points, so a Retina Mac opens a
  1280x720 point window, which fits every MacBook screen. The tool reads the display's scale from the
  game's log and corrects the request, also on a scaled Windows desktop.
- `mac-default`: 2560x1600 real pixels, DRIG's default 1280x800 point window on a Retina display.
- `--size WIDTHxHEIGHT` takes any other size in real pixels.

### Mac fullscreen at fixed half resolution

On the 14-inch M4 MacBook Pro, the game fills a 3024×1890 surface. All three modes render the scene
at **1512×945** (half the width and height, one quarter of the pixels). The HUD uses the output size.
SMAA uses bilinear scaling with MetalFX off. Spatial and Temporal use the same fixed input. Auto height
is disabled. All three paths can reuse the filtered sky lighting in a race, including
SMAA with MetalFX off (G513, backlog row 618).

After building, run the Detroit check first. Run the second command only after `DONE`.

```sh
python3 tools/aa_benchmark.py --game-root "/path/to/Grid" --mac-fullscreen 3024x1890 --scene detroit-fence-with-smoke --mode metalfx-temporal --quick --out local/aa-benchmark/try-fullscreen
python3 tools/aa_benchmark.py --game-root "/path/to/Grid" --mac-fullscreen 3024x1890
```

Use the physical size of the game's fullscreen surface on your display. The tool checks the host
window's mode, the output size and the fixed render size. It also checks the active scaler and its
input when using MetalFX. A route without an event profile passes its generated settings file
explicitly so the game uses the same fullscreen host on every track. The 48 runs have their own
results directory, separate from the windowed tests. Use `--exe /path/to/target/release/grid-app` if
you selected a different Cargo target directory.

The [M4 results](../README.md#smaa-and-metalfx-performance-on-apple-m4) from 25 December 2026
cover 46,757 frames in 48 accepted drives on `81ff2e17`. The tool repeated two pairs
in the second Shibuya scene because their average FPS differed by more than 3%.
It used both replacement passes for SMAA and Spatial with Original reflections.
Each accepted drive logged `metal_sky_cache active=true` and `metal_sky_cache staged=true`.
The largest gap between accepted passes was 2.98% for average FPS and 21.54% for
1% low (Spatial with Original reflections on the Shibuya repeat). Treat small
differences in lows with caution.

#### Effect of sky lighting reuse

On the earlier G513 build (`e7f8eb4f`), I repeated the SMAA tests with Static reflections twice with `GRID_SKY_CACHE=0` on the same binary.
I compared only the ticks shared by the four drives in each row. This gives slightly different
intervals from the six-column README table. The earlier `581469f2` build also predates a scenery
lighting change, so the control here isolates the cache more closely.

| Scene | Ticks | Cache off, FPS | Cache on, FPS | Mean frame time saved |
| --- | ---: | ---: | ---: | ---: |
| Donington Park, two turns | 130–1764 | 40.87 | 67.59 | 9.67 ms |
| Detroit, fence and smoke | 130–694 | 32.53 | 47.42 | 9.65 ms |
| Shibuya, BMW and smoke | 132–885 | 30.89 | 46.14 | 10.69 ms |
| Shibuya, BMW and smoke (repeat) | 132–886 | 30.87 | 46.34 | 10.81 ms |

On Donington with **Original** reflections and SMAA (ticks 129–1762), average FPS rose from
35.52 to 55.89 and p95 frame time fell from 31.44 to 22.78 ms. The slowest frames got worse.
The 1% low fell from 27.54 to 26.22 FPS and p99 rose from 34.84 to 36.92 ms.
The [G514 follow-up](#donington-with-original-reflections) below isolates the presentation delay.

For the control, set `GRID_SKY_CACHE` to `"0"` in the `environment` object of a temporary copy of
`tools/aa_benchmark_scenes.json`, point the runner's `CONFIG` at that file and use a separate
`--out` with `--mode smaa --reflections static`. The runner filters inherited `GRID_*` variables.

I checked image quality separately in SMAA using one simulation tick per frame with interpolation
off. I compared 43 pairs of 3024×1890 screenshots with matching car and camera poses. These covered
elevation changes and camera switches at Donington, Detroit and night Shibuya. Four pairs used native
rendering and 39 used the fixed half-size view. No pair had a mean absolute RGB difference above
0.008 levels on a 0–255 scale. At most 0.011% of pixels in any pair changed by more than eight levels
in any channel. I saw no visible lighting regression in the samples. Individual frames cannot rule out
flicker between captures.

#### Donington with Original reflections

The [Metal trace](GRAPHICS_ARCHITECTURE.md#immediate-presentation-on-apple-silicon-g514)
showed uneven display intervals when the drawable pool ran dry. With G514 the engine commits
the current present before waiting up to 32 ms for the preceding GPU completion. The change
leaves the sky filter, reflections, sample coverage and scaling intact.

I ran two pairs in ABBA order with the same executable. A set
`GRID_METAL_IMMEDIATE_OVERLAP=0` in the benchmark environment. B used the default.
Over ticks 129–1765 the 1% low rose from 26.26 to 37.59 FPS and p99 fell from 36.41 to
24.79 ms. Average FPS stayed close at 55.38 and 55.27. The two A means differed by
more than 3%, so I kept this diagnostic series separate from the README results.
These are engine intervals. The trace above measures display intervals separately.

For the final comparison I ran two more controls for each switch and used the two
default passes from the M4 table. I pooled only ticks 130–1762, shared by all six
drives on `81ff2e17`. The table above in the README uses ticks 129–1759 across
all six modes for Donington. Each percentile here is the nearest rank.

| Sky cache | Wait for preceding completion | Frames | Average FPS | 1% low FPS | p95 ms | p99 ms | Over 33⅓ ms |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| On | Off | 2,962 | 56.67 | 26.67 | 22.59 | 35.85 | 1.92% |
| Off | On | 1,866 | 35.71 | 28.62 | 30.87 | 32.38 | 0.64% |
| On | On | 2,961 | 56.67 | 39.65 | 20.78 | 23.66 | 0.00% |

With the cache active, the two control lows were 26.68 and 26.65 FPS.
Both default passes improved on them at 40.89 and 38.53 FPS. The longest
default interval in this sample was 30.38 ms. For a repeat, use
`--scene donington-full-turns --mode smaa --reflections original`.
Set only the switch being tested to `"0"` in the temporary configuration
as in the sky cache control. Leave both unset for the default runs.

In separate drives I compared 22 pairs of fullscreen captures with the wait
off and on. I matched the tick, car and camera poses with interpolation off
and excluded the live timing HUD area. The largest mean absolute RGB difference
was 0.083 levels or less out of 255. At most 0.045% of pixels in any pair
differed by more than eight levels in any channel. The largest cluster at
tick 265 was on moving flags. At tick 701 I saw no loss of detail on the
spoiler or rear light. This checks sampled frames, not every frame in motion.

## Build

The program needs the default features: `dev-tools` has the trace, the scripted drive and the other
switches. A player build (`--no-default-features`, every published release) has none of them, and the tool says so.

**Windows**, with the DLSS SDK configured in `local/dlaa/desktop-dlaa.json`
([GRAPHICS_DLSS_QUALITY.md](GRAPHICS_DLSS_QUALITY.md)):

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File tools\build_benchmark.ps1
```

It builds with `--features dlaa,paint-specular`, copies the program and `nvngx_dlss.dll` to
`local\aa-benchmark\bin-<revision>` and prints the command for the measurement. Without the SDK build
plain `cargo build --release -p grid-app --bin grid-app` and measure `--mode smaa`.

**macOS** (prerequisites in [MACOS.md](MACOS.md): Xcode Command Line Tools, CMake, Rust 1.99.0):

```sh
cargo build --release --locked -p grid-app --bin grid-app
```

If the checkout path contains spaces, set `CARGO_TARGET_DIR` to a path without spaces before building.
Otherwise the SDL3 linker search path can end at the first space. Pass the resulting executable to
the benchmark with `--exe`.

On macOS, keep the desktop session comparable between runs. The benchmark prints
the total and on-screen Quartz window counts when available and notes if the Steam
client is running. It reads only window IDs before timing begins. It never requests
window titles or images. These observations do not invalidate runs. A large number
of off-screen windows can make other apps' window queries expensive, even at low CPU
load. See [the Metal controls](../log/G0522.md). Use a new `--out` directory for
a different session so cached runs do not enter the comparison.

## Run

```sh
python3 tools/aa_benchmark.py --game-root "/path/to/Grid" --dry-run   # commands and expected minutes
python3 tools/aa_benchmark.py --game-root "/path/to/Grid"
```

The program defaults to `target/release/grid-app`; `--exe` names another one. The private Mac app has the
game in `/Applications/DRIG.app/Contents/Resources/Grid`.

- Expected time: Windows 48 runs, about 27 minutes. A Mac runs both sizes: 112 runs, about 90 minutes;
  `--size 1440p` alone about 38, and `--quick` halves each. These estimates cover the windowed tests.
- Nobody may use the machine meanwhile. Charger in, Low Power Mode off, no other programs.
- The tool brings the window to the front. If the system refuses, it asks for one click on the game window.
- Ctrl+C stops it. The same command goes on where it stopped; finished runs are kept. Another program,
  scene file or number of passes needs another `--out`.
- Results: `local/aa-benchmark/<start of the program's hash>/`: `table-<size>.md`, `summary.json`
  (machine, system, graphics driver, tick ranges, both passes) and per run `run.log.gz`, `command.json`, `result.json`.

### Windowed checks for the coordinator on the Mac

1. `git pull` on main, build with the command above, run `--self-test` and `--dry-run`.
2. Check one combination before the long run: `--scene detroit-fence-with-smoke --mode metalfx-temporal --quick --out local/aa-benchmark/try`.
   Check the window size, focus and active MetalFX mode in the log.
   A failure prints its reason; the log is `run.log.gz` in the run's folder.
3. Then the full run. Report `table-*.md`, `summary.json` and the spread. Do not edit the README; the tables go to the coordinator.
