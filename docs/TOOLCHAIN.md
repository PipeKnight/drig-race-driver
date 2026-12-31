# Research toolchain

## Android toolchain — 17 October 2026 (P9)

Checked first: no Android SDK, NDK, adb, Gradle, `JAVA_HOME` or `ANDROID_HOME` existed on PATH, in `%LOCALAPPDATA%\Android` or in `C:\Users\debros\Tools`. The only JDK found is the 21.0.9 runtime bundled with the Songs of Syx Demo game (Phase 0). A game's private runtime can change with that game's updates, so a separate JDK was installed. Everything is under `C:\Users\debros\Tools` (not the repository, not OneDrive), and the downloads are kept in `Tools\downloads\`. Used by `tools/build_android.ps1` ([ANDROID.md](ANDROID.md)).

| Component | Version | Location | Source and verification |
|---|---|---|---|
| Android SDK Command-line Tools | 22.0 (`commandlinetools-win-15859902_latest.zip`) | `Tools\android-sdk\cmdline-tools\latest` | https://developer.android.com/studio "Command line tools only"; SHA-256 `90ae805d20434428bffcb699c290860f19bb5f66a67e6b330067e3de801fb04a` matches the page |
| Platform-Tools (adb) | 37.0.1 (adb 1.0.41, 37.0.1-15733141) | `Tools\android-sdk\platform-tools` | `sdkmanager` from Google's repository; sdkmanager checks each archive against the checksum in the repository manifest |
| Build-Tools | 36.1.0 | `Tools\android-sdk\build-tools\36.1.0` | sdkmanager |
| SDK Platform | `platforms;android-36` revision 2 | `Tools\android-sdk\platforms\android-36` | sdkmanager; the plan's targetSdk 36 |
| NDK | r30 LTS, 30.0.16248370 | `Tools\android-sdk\ndk\30.0.16248370` | sdkmanager (`ndk;30.0.16248370`); the version listed on https://developer.android.com/ndk/downloads |
| JDK | Eclipse Temurin 21.0.12.1+1 LTS (`OpenJDK21U-jdk_x64_windows_hotspot_21.0.12.1_1.zip`) | `Tools\jdk\jdk-21.0.12.1+1` | Adoptium API / GitHub release; SHA-256 `f9d6e191ab098c0d416e7d588a24420a8621cd2f4720dab2459b8b7b2d2d8b4e` matches the published `.sha256.txt` |
| Gradle | 9.8.1 (`gradle-9.8.1-bin.zip`) | `Tools\gradle\gradle-9.8.1` | https://services.gradle.org; SHA-256 `dce76f55f8e251a3a1f130eb120f30b3d271de2b76c9b0729d316b5a1b6dc01f` matches the published `.sha256`. AGP 9.4 needs Gradle 9.6.0 or newer (https://developer.android.com/build/releases/about-agp) |
| Android Gradle Plugin | 9.4.1 | Gradle cache `Tools\gradle-home` | pinned in `android/gradle/libs.versions.toml`, from Google Maven at build time. No Gradle wrapper, so no binary jar in Git: the script calls the pinned Gradle |
| GameActivity | `androidx.games:games-activity:4.4.0` | Gradle cache | android-activity 0.6.1 bundles the 4.4.0 C sources and names 4.4.0 in its README. 4.4.1 and 4.4.2 exist but are not used |
| JUnit (F365) | `junit:junit:4.13.2` (testImplementation) | Gradle cache, from Maven Central | desktop unit tests of the first-run copy, `gradle -p android testDebugUnitTest` |
| cargo-ndk | 4.1.2 | `Tools\cargo-ndk-4.1.2\bin` | `cargo install cargo-ndk --version 4.1.2 --locked --root ...` from crates.io (cargo checks the registry checksums) |
| Rust target | `aarch64-linux-android` for rustc 1.99.0 | rustup | already installed in P0 (PLATFORMS_AND_INPUT_RESEARCH.md 1.1) |

Licences: on 17 October 2026 the owner approved, in chat, accepting the Android SDK License and the Android SDK Preview License. `yes | sdkmanager --licenses` accepted all eight offered licences. The six that were not approved (Google TV, Android XR, ARM DBT, Glass GDK, microXR, MIPS system image) were withdrawn at once by deleting their files from `android-sdk\licenses`. Only `android-sdk-license` and `android-sdk-preview-license` remain. None of the six covers an installed package.

## Identity check (F458)

The solo and 12-car identities in PROJECT_LOG are the sha256 of the race tool's standard output.
- Rebuild the binary first: `cargo test` builds test harnesses, not the bin targets, so a
  `target/release/grid-opponent-race.exe` from before a rebase silently gives the old hash
  (19 October 2026: a post-F444 tree reported the pre-F444 solo hash).
- Inputs: the purchased ROOT `C:/Program Files (x86)/Steam/steamapps/common/Grid`; CD01
  `local/body-contact-directions.bin` (sha256 ea8d8bff…79c7); BP01
  `local/body-impact-parameters.bin` (sha256 493380e1…946d). No other GRID_* variable affects the
  race tool unless named below.

```
cargo build --release -p grid-tools --bin grid-opponent-race
# GRID_DEFORMATION_PARAMETERS and GRID_AI_CHARACTERISTICS unset:
target/release/grid-opponent-race "$ROOT" CD01 BP01 1 11200 ai | sha256sum    # solo
target/release/grid-opponent-race "$ROOT" CD01 BP01 12 11200 ai | sha256sum   # 12-car
# and the 12-car again with both variables set (DF01 and the characteristics)
# with both set, a 3000-tick Detroit derby, where body panels detach and become bodies (F565):
target/release/grid-opponent-race "$ROOT" CD01 BP01 --route tracks/usa/detroit/route_8 --demolition --cars stk 12 3000 ai | sha256sum
```

`tools/prepush.ps1` (full tier) runs these four and compares them with `tools/identity.tsv`.
A commit that changes an identity on purpose updates that file and names the change in its log entry.

### The same race on every system

The same source and inputs give the same race on Windows and Linux, to the last bit, and on ARM64 Linux
under qemu (row 885). macOS and a real phone are not tested.
- The platform's own maths functions (`sin`, `atan2`, `powf` ...) round differently on each system.
  The simulation calls `grid_math::SimMath` instead (`x.sim_sin()`): the pure-Rust `libm` crate at a
  fixed version. Sound, smoke, flames, animation and all of grid-app keep the standard functions.
- `tools/check_sim_math.py` refuses a standard one in `src/` of grid-world, grid-formats and grid-tools
  (sanity step of every push). A new file is checked by itself; a file of sound or pictures goes into
  the script's `PRESENTATION` list.
- `cargo test -p grid-math` compares each function's results with digests in the source. CI runs it on
  Linux, Windows and, for a release, macOS.
- `tools/race_hashes.py run OUT.tsv` runs 46 races (the four above, six more tracks with three seeds
  each, `grid-soak quick`); `compare A.tsv B.tsv` lists the races that differ between two systems. Run it
  on two systems after a change to the simulation's arithmetic or a new Rust version.
- A new `libm` version may round differently: it changes the digests and the identities on purpose.

## Git hooks (F878)

Owner request, 2026-11-20: every commit gets the cheap checks automatically, so a contributor who
never runs `tools/prepush.ps1` still cannot commit the common mistakes. Install once per clone:

```
py -I tools/hooks/install.py                 # git config core.hooksPath .githooks
py -I tools/hooks/install.py --uninstall     # remove it
py -I tools/hooks/test_hooks.py              # self-test: one scratch commit per rule
```

`core.hooksPath` lives in the clone's shared config, so all worktrees of the clone use the hooks of
their own checked-out `.githooks/`. A branch from before F878 has no `.githooks/` and runs no hooks
until it is rebased. Git never installs hooks by itself, so a fresh clone needs the install step
(README "Contributing").

`.githooks/pre-commit` and `.githooks/commit-msg` are POSIX sh wrappers (kept LF by
`.gitattributes`). They find Python 3 (`GRID_PYTHON`, `py -3`, `python3`, `python`) and run
`tools/hooks/check_commit.py`, standard library only, so the same hooks work on Windows (Git
for Windows' sh), macOS and Linux. The script reads the staged content, not the working tree. It
refuses a commit on:

- a leftover conflict marker in a staged line;
- CR in a text file under `third_party/` (F877; binary files with a NUL byte are skipped);
- a file under `local/` (only possible with `git add -f`), an original game file type (`.pssg`,
  `.raw`, `.jpk`, `.wip`, `.wim`, `.cqtc`, `.bik` and the other types of the Steam install), a
  binary (`.exe`, `.dll`, `.pdb`, `.apk`, `.rdc`, `.dmp`, ...) or any file over 5 MiB (the largest
  tracked file is 3 MiB);
- a NUL byte in a staged `.md` file (GitHub then renders the whole file as plain text; F1177);
- a staged `.py` file that does not parse, or a `.ps1` file that does not parse (Windows only;
  elsewhere a note);
- a relative Markdown link on an added line whose target does not exist (links into `local/` are
  skipped), the same rule as prepush;
- `tools/log_entry.py check --no-fetch` failing, when the commit touches `log/` or
  `PROJECT_LOG.md` (fix with `check --fix`);
- (commit-msg) an AI attribution line: `Co-Authored-By:` naming an AI tool, or "Generated
  with/by" Claude, Codex, Copilot or ChatGPT. Plain "AI" is allowed: it means the opponent
  drivers in this project.

Not in the hooks, by design: `cargo fmt` (the tree is not rustfmt-clean: `cargo fmt --all
--check` reported 4203 differing hunks on 2026-11-20, and a formatting pass would touch most files
at once), tests and Clippy (minutes; they stay in prepush), and commit identity (contributors
commit under their own names; sessions follow AGENTS.md). Trailing whitespace is not a failure,
as in prepush. The hooks run on `git commit` and `git commit --amend`, where they see only the
change against the amended commit. `git rebase` replays commits without them. Do not bypass them
with `--no-verify`. If a rule is wrong for a real case, change `check_commit.py` and its
self-test in the same commit.

Concluding a merge, a cherry-pick or a rebase stop with `git commit` runs the hooks too. While
such an operation is in progress, `tools/log_entry.py check --fix` only resolves and stages the
`log/`, `log/INDEX.md` and `PROJECT_LOG.md` conflicts, then stops with "a rebase or merge is in
progress": numbering and renumbering wait for push_main, which runs `check --fix` on the
finished commit. The hook's plain `check` then checks the resolved state that is about to be
committed, so the concluding commit passes when that state is valid and is refused when, for
example, an entry number holds another entry than on origin/main. (Until the log entry "Commit
hook refused merge conclusions" the plain check refused every commit while `MERGE_HEAD` or a
rebase existed.) `git rebase --continue` itself does not run pre-commit.

Owner-PR merges keep the PR's commits, so GitHub shows the PR as merged (never re-squash them
into a new commit). In a temporary worktree on origin/main:

```
git fetch origin pull/N/head:refs/pr/N
git merge --no-ff refs/pr/N                       # log/ conflicts: py -I tools/log_entry.py check --fix
git commit                                        # only when the merge stopped; owner identity, hooks run
git config --worktree rebase.rebaseMerges true    # push_main's rebase then keeps the merge
powershell -NoProfile -ExecutionPolicy Bypass -File tools\push_main.ps1
```

`rebase.rebaseMerges` makes push_main's `git rebase origin/main` replay the merge commit instead
of flattening it; if main moved and the replayed merge conflicts in `log/` again, push_main
resolves it with `check --fix` as for any rebase stop. A PR entry whose number main already
holds is renumbered by `check --fix` (main's entry keeps the number). Do not use
`git merge -s ours` plus a separate content commit as a workaround: a replayed `ours` merge
conflicts again.

Measured on 2026-11-20 (this PC): the self-test makes 18 commits in about 21 s, about 1.2 s per
commit including the git calls. Most of that is Python start-up and PowerShell for `.ps1` files.

## Continuous integration (GitHub Actions)

`.github/workflows/ci.yml` runs on every push to main, every pull request into main, and by hand
(`workflow_dispatch`). It runs only what works without the proprietary game: no GRID files, keys
or secrets are in the workflow, and its token can only read the repository.

| Job | Runner | Steps |
|---|---|---|
| Linux | `ubuntu-24.04` | apt: `pkg-config libasound2-dev libudev-dev libwayland-dev libxkbcommon-dev` (bevy_audio's ALSA, gilrs' udev, winit's Wayland/xkbcommon); `cargo clippy --release --workspace --all-targets -- -D warnings`; `cargo t --no-fail-fast` |
| Windows | `windows-2025` | the same Clippy command (Windows-only code, rust-lld from `.cargo/config.toml`) |
| Android | `ubuntu-24.04` | `rustup target add aarch64-linux-android`; NDK 30.0.16248370 through the runner's `sdkmanager`; `cargo install cargo-ndk --version 4.1.2 --locked`; `cargo ndk -t arm64-v8a -P 31 clippy --release --lib -p grid-app -- -D warnings` (the command of `tools\build_android.ps1 -Clippy`, F1462) |

All jobs install the toolchain named by `rust-toolchain.toml` (`rustup toolchain install`) and use
`Swatinem/rust-cache` v2.9.3; only main saves the cache, so pull requests reuse it without
filling the 10 GB repository cache limit. Actions are pinned to commit hashes (checkout v7.0.1
`3d3c42e5`, rust-cache v2.9.3 `d1527c8f`, read with `git ls-remote` on 2026-11-24). A pull
request's run is cancelled by a newer push to it; pushes to main always finish.

The Linux job runs its tests even when Clippy failed (`if: !cancelled()` and the toolchain
installed). Before F1668, one lint on main skipped the tests of
every later push. The job is still red then.

`.github/workflows/objdiff-report.yml` (since F1155)
re-uploads the committed objdiff report (`docs/re/objdiff_pilot/report.json` and
`report-info.json`) as the artifact `GRID_PC_report` on every push to main, for decomp
progress trackers. It checks out only that folder, uses no secrets and no game files, and
has a 5-minute limit; it builds nothing, so it does not lengthen `ci.yml`, and `.github/` is
in prepush's docs tier (docs/re/OBJDIFF_PILOT.md, "CI artifact").

What CI leaves out, and why:
- **Asset tests.** Every test that reads the purchased game or the private parameter files is
  `#[ignore = "requires ..."]`; prepush runs them with `--include-ignored` and the `GRID_*`
  paths, CI runs the default set (`cargo t` without `--include-ignored`, no `GRID_*` variables).
  The game-root discovery finds no Steam library on a runner. The 2026-11-24 run found one non-ignored test that needed the ignored `local/` folder
  (`surface_rgb::tests::transform_failure_in_later_row_keeps_all_purchased_cpu_maps` uses it as
  its scratch root and panicked in `canonicalize`); it now creates the folder (F913). A new test
  that needs the game or `local/` content must be `#[ignore = "requires ..."]`.
- **`cargo fmt --check`.** The tree is not rustfmt-clean (2026-11-24: 4280 hunks in 273 files,
  see "Git hooks"); the step joins CI when a formatting pass has landed.
- **Hardware comparisons of other vendors.** `sse_approx::tests::tables_match_this_cpu` compares
  the Intel-measured RCPPS/RSQRTPS tables with the host instruction and so runs only on
  GenuineIntel; the hosted runner's CPU gave a different RSQRTPS and failed runs #1 and #3 (F917).
  The vendor-independent digest test checks the tables everywhere. The Linux job prints the
  runner's CPU (`lscpu`) before the tests.
- **Render smoke, identity check, `grid-soak quick`.** They need the game data (prepush and the
  build gate run them locally).
- **Android, macOS, Linux packaging.** Built by the release tools, not by CI (the Android job
  only runs Clippy for the Android target).

Linux-only failures so far, each found on main after the push: the Intel-only vendor test
(F913/F917), case-sensitive file lookups in grid-tools tests (F1388) and a test static used only
under `#[cfg(windows)]` (F1461, `dead_code` from `-D warnings`). Since F1461 push_main prints a red banner when the
newest finished CI run on main failed (`gh run list`; it never blocks a push, which may be the
fix). Linux tests run only on CI; `cargo t` in WSL takes about 7 min.

**Compiler warnings fail the gate.** A build step fails when its log holds a compiler warning from `crates/` and names the first one (`tools/crate_warnings.ps1`); skipped steps are listed as unchecked. It reads the log only and takes no build time; Clippy's own rules are still checked in CI.

**A program that does not start is named as such.** `0xC0000142` (exit code -1073741502) means that Windows could not start a process; on 28 December 2026 it came when the session held over 560 processes, and cargo, `rust-lld` and `git fetch` failed alike. A step whose log holds only this error still fails, but its status and push_main's last line say so (`tools/start_failures.ps1`): run push_main again, the code needs no change. With another error in the same log the step reads as an ordinary failure.

**A test that passed but whose process does not end runs once more.** Since 1 January 2027 a process on the PC sometimes waits for ever in its own exit, about one in 2,700 to 6,000 (row 1062), and a full gate starts about 3,600. When a test step failed only for that reason, each such test had printed its "ok" and there are at most three in the gate, it runs exactly these again, each in its own process (`tools/hang_rerun.ps1`). Each must pass and end. The step's status names them (quote it in the log entry), and every case is a line in `C:\cargo-build\build-lock\hung-tests.log`, which shows whether it gets more frequent. A failed test, or one that was still at work when it was stopped, fails the gate as before.

**One large compiler at a time when memory is short.** With less than 24 GiB of free commit, the gate and the precheck build the grid-app binary before its test program instead of both at once (`tools/build_order.ps1`, about 7.5 GB each); the step's status says which way was taken.

**Clippy only in CI (F1462).** The owner preferred a short push_main to catching every Clippy
error before the push: a red main now shows in the banner, and the next push fixes it. Since
F1462 prepush runs no Windows, Linux or Android Clippy by default; CI runs all three on every
push to main. Measured before the change (1-14 December 2026, push-lock history and 280
prepush `summary.md` files): push_main held the push lock for a median 32 min (p90 66 min) in
the crate tier and 43 min (p90 87 min) in the full tier; lock waits for other sessions' builds
were 47 % and 58 % of the gate time. The Clippy steps were 5-7 min of build-lock work per
gate (Windows about 100 s, Android about 90 s, Linux 130-225 s). A crate with no local test
step (grid-probes, settings, a minor grid-tools CLI) keeps its own Clippy, so it still compiles
before the push; `prepush.ps1 -Clippy` (or `GRID_PREPUSH_CLIPPY=1`) runs all three locally, for
a change that touches `cfg(windows)`, `cfg(target_os = ...)` or other platform code. A gate on the
helper machine does run the Linux Clippy, beside its other steps ("Helper machine for push gates").

CI does not replace `tools/prepush.ps1`: it runs none of the asset tests or identity checks, which
are where simulation regressions show. It catches a change that breaks the build, Clippy (since
F1462 only here) or a data-free test on Linux, Windows or the Android target, including pull requests from contributors who do not own the
game. `.github/**` takes prepush's docs tier: the workflow is no cargo input.

Measured on GitHub (2026-11-24, cold cache): Linux job 21 min 16 s (run #1) and 22 min 18 s
(run #3), of which about 17-18 min compile; Windows Clippy 6 min 0 s and 3 min 54 s. Both runs
failed on the vendor test above, and rust-cache saves nothing after a failed job by default, so
every run compiled cold; `cache-on-failure: true` now saves the cache of a failed main run too.

Local equivalent of the Linux job (validated in WSL Ubuntu 24.04 in a fresh clone, so no `local/`
and no `GRID_*` variables):
- `cargo clippy --release --workspace --all-targets -- -D warnings`: clean, 130 s cold (20 threads);
- `cargo t --no-fail-fast`: 1539 passed, 0 failed, 329 ignored in 18 test binaries; 434 s, of which
  7 min compile and about 1 s of test run; `target/` 3.2 GB.

The Windows Clippy command passed on this PC in 100 s on a seeded build dir. GitHub's standard
runners have 4 vCPUs, so a cold run takes several times longer than these numbers, and
rust-cache shortens later runs; the first runs on GitHub give the real wall time (record it here).

## Pre-push tiers, build lock and release (F534)

The full pre-push gate (release tests with `--include-ignored`, workspace Clippy, the identity
check and `grid-soak quick`) took 15–24 min even for pushes that changed only Markdown (F526,
F529). `tools/prepush.ps1` runs only what the changed files need:

```
powershell -NoProfile -ExecutionPolicy Bypass -File tools\prepush.ps1          # check before a push
powershell -NoProfile -ExecutionPolicy Bypass -File tools\prepush.ps1 -Plan    # classification only
powershell -NoProfile -ExecutionPolicy Bypass -File tools\prepush.ps1 -Full    # the whole gate
```

It fetches origin, takes every path changed since the merge base with origin/main (committed,
uncommitted and untracked; renames as both names), classifies each and runs the highest tier any
path needs. It prints each path's tier and reason, the tier line ("tier crate [grid-app] because
…"), each step's result and time (and its wait for the build lock), and writes the logs and
`summary.md` to `local/prepush/<time>/`. It warns when HEAD is not rebased on origin/main.
Exit code 0 when every check passed.

| Tier | Runs | Chosen for |
|---|---|---|
| docs | no cargo: `git diff --check` (conflict markers fail, whitespace is listed), relative Markdown links on added lines must exist (links into `local/` are skipped), changed `.ps1` files must parse, changed `.py` files must parse, `tools/log_entry.py check` when that tool exists, `tools/fidelity_progress.py` (the table check of the "Fidelity backlog items" workflow) when `docs/FIDELITY_BACKLOG.md` or that tool changed (F1036), no text file under `third_party/` may contain CR (F877) | `docs/`, `log/`, `*.md`, LICENSE, .git* files, `.github/` (the CI workflow, no cargo input), launchers `*.cmd` (the build gate smoke-runs them), `android/` (no cargo check covers it: build an APK), `tools/` scripts that no Rust code names (comments do not count) |
| crate | that crate's release tests with `--include-ignored` (a crate without a local test step gets `cargo clippy --release -p CRATE --all-targets -- -D warnings` instead; other Clippy runs in CI since F1462, and beside the tests on the helper machine); for grid-app also the render smoke (below) | `crates/grid-app/**` and `settings/**` (grid-app's tests read the profiles); `crates/grid-probes/**` (Clippy only); grid-tools binaries other than grid-opponent-race and grid-soak; grid-formats `tests/`/`examples/` |
| workspace | the whole release test suite and the render smoke (on this PC workspace Clippy only with `-Clippy`) | grid-formats modules the simulation cannot reach; a `tools/` file named by Rust code outside comments |
| full | workspace + `cargo build --release -p grid-tools --bin grid-opponent-race --bin grid-soak`, the identity check against `tools/identity.tsv`, `grid-soak quick` | `crates/grid-world/**`, the grid-tools library and its race/soak binaries, sim-reachable grid-formats modules and `lib.rs`, the root Cargo.toml, rust-toolchain, `.cargo/`, `tools/identity.tsv`, and any path the table does not name |

**Dependency changes (F994 item 2).** `third_party/<crate>/**` (the vendored patches),
Cargo.lock, `crates/*/Cargo.toml` and `crates/*/build.rs` used to be full. Now
`tools/dep_affected.py` maps them through Cargo.lock's reverse dependency graph to the workspace
members that use the changed packages (for Cargo.lock: the packages whose entry changed against
the merge base): crate tier when those are only grid-app and grid-probes, full otherwise, and
full when the graph cannot be read. `LICENSES/**` and `third_party/README.md` are docs. In the
week before F994, 8 of the 12 failed full gates were full only because of `third_party/` paths and
3 more because of Cargo.lock/Cargo.toml together with `third_party/`; those patches (bevy_render,
bevy_pbr, wgpu-core) reach grid-app alone, so those 8 now take the crate tier [grid-app]; the
other 3 depend on which packages their Cargo.lock change touched.
A passing higher tier covers the lower ones through the pass cache (below). Self-test:
`py -I tools/dep_affected.py --self-test`.

Why these rules. The crate graph is grid-formats → grid-tools → grid-app and grid-world →
grid-tools; grid-world has no dependencies, grid-probes depends on formats, world and tools, and
nothing depends on grid-app or grid-probes. grid-opponent-race and grid-soak are grid-tools
binaries, so no grid-app or grid-probes change can move an identity or a soak result; grid-app's
own behaviour is covered by its tests and by the build gate before each playable. For
grid-formats the script computes at every run which modules are reachable from grid-tools or
grid-world (`grid_formats::` paths and `use grid_formats::{…}` lists, then closed over the
crate's own `crate::`/`super::` references in both directions, since a module that uses
reachable code could add impls to reachable types). On 21 October 2026, 40 of 47 modules were
reachable; only action_map, etc2, graphics_grade, language, skidmarks, track_lighting and
tree_placements take the workspace tier. The grid-tools library is always full (inherent impls
and trait impls in any module can reach the race tool without a path to it). The decision
table is in the header of `tools/prepush.ps1`; when unsure it goes up a tier.

Render smoke (F714). No test draws through the GPU, so F710's wgpu validation error (a skinned
mesh layout without a skin bind group, every grid-app render) passed the crate tier. When grid-app
is in the crate tier, and in the workspace and full tiers, the gate builds the release grid-app
(`build-grid-app`) and renders one offscreen frame of Washington route 0 with the Donington scene
objects, looking at skinned armco (`--camera 214,2.4,874 --look-at 223,1.0,893`; `render-smoke`,
10-60 s, picture in the run folder). The faulty F710 build fails it (exit 1, three caught
rendering errors); it passed `--view start`, which has no skinned mesh in frame. A non-zero
exit, a "Caught rendering error" line, no picture or no exit within 5 minutes fails it. It
covers the first frame of the static viewer only, not driving or breaking props.

Shader checks (F2179). A shader that does not compile leaves its objects out of the picture; the
game writes one line into its log and goes on. Two checks look for that:

- `shader_errors::tests::every_shader_compiles` (grid-app, no graphics card and no game files, so it
  runs in every tier that tests the crate). It finds the shaders in the source itself: every
  `text, "name.wgsl"` of a Rust file, whether the text is a file, a constant, `concat!` or `format!`,
  and Bevy's shaders with the changes the game makes to them at the start. Bevy's own `ShaderCache`
  puts the imports together and naga checks the module, with the defines that real pipelines asked
  for (`crates/grid-app/src/shader_errors/variants.tsv`), by day, by night and by a phone's night. A shader without a
  record is tried with the defines of Bevy's material passes, and a define that our code can set but
  no record has is tried on top of the recorded ones. WGSL that reaches no compiled shader fails the
  test. It does not compare a shader with its bind groups or vertex buffers: only a device does.
- A run that takes pictures (`--render`, `GRID_WINDOW_SHOTS` and the other picture switches) ends with
  exit code 1 when a pipeline failed or still waits for a shader or an import. Every run prints a
  `shader_error state=failed|missing pipeline="..."` line for each, once; the scripts in `tools/` that
  read the log fail on it (`tools/tests/test_capture_scripts.py`).

After a change of the defines, record them again: run scenes that use them with
`GRID_SHADER_VARIANTS=1` and give the logs to `py -I tools/shader_variants.py LOG...`.

Linux Clippy (F1461; since F1462 only with `-Clippy` or `GRID_PREPUSH_CLIPPY=1`, CI runs it on
every push). Wherever Clippy runs (every tier but docs, and `-Precheck`), the gate also
runs `tools\linux_clippy.ps1` under the same build-lock hold (`linux-clippy`, limit 20 min): the
CI Linux job's Clippy in WSL2 `Ubuntu-24.04`, on the changed crates (crate tier, precheck) or the
workspace (workspace and full tiers). It copies the working tree (`git ls-files`, so uncommitted
edits count) to `~/drig-clippy/src` on the ext4 disk and keeps `~/drig-clippy/target`, so a
later run re-checks only what changed. Windows Clippy compiles `cfg(windows)` code in and the
rest of it away, so an item that only Windows code uses is dead code only on Linux (row 198's
`DX12_LOSS` test static, six red pushes). Without WSL, the distribution or cargo in it the step
says "skipped (no WSL Linux toolchain)"; GRID_PREPUSH_LINUX=0 skips it on purpose. Setup:
docs/LINUX.md (rustup with `rust-toolchain.toml`, the apt packages of the CI job).

Android Clippy (L11, F1118; since F1462 only with `-Clippy`, CI's Android job runs it on every
push). Wherever the render smoke runs, the gate also runs `tools\build_android.ps1 -Clippy` under the same build-lock hold
(`android-clippy`, limit 20 min), so `cfg(target_os = "android")` code is compiled before a
push; F779's Android E0425 had passed every tier. Without the Android tools the step says
"skipped (no Android tools)"; GRID_PREPUSH_ANDROID=0 skips it on purpose. Still not covered:
the APK packaging and the real app (`tools\build_gate.ps1`).

**Measured** (21 October 2026, this PC, other sessions building; logs in this worktree's
`local/prepush/`):

| Change | Tier | Wall time | Steps |
|---|---|---|---|
| a Markdown line in docs/ | docs | 2.3 s (fetch included) | sanity 0–1 s |
| a comment in crates/grid-app/src/main.rs | crate [grid-app] | 536 s | grid-app recompile + tests 509 s, Clippy -p grid-app 20 s |
| the same edit, `-Full` | full | 1281 s | tests 718 s, Clippy 38 s, race/soak build 1 s, identity 144 s, soak 371 s |
| nothing to compile, `-Full` | full | — | tests 608 s (grid-app 425 s, grid-tools 173 s, the rest 8 s), identity 74 s, soak 274 s |
| first run in a seeded worktree | full | — | tests 998 s (our four crates compiled), Clippy 56 s, build 53 s |

grid-app's own asset tests (425 s with nothing to compile) dominated the grid-app tier, so that
tier was about 2.4x faster than the full gate, not more (21 October; for 27 October see
the table below).

**Measured, F626** (27 October, release, this worktree's `local/prepush-speed/runs/`; "before" is
origin/main's prepush.ps1 and tests, "after" this change; same base 016d333c except B1/B2 on
c4a2fe2f; lock wait is other sessions' builds):

| Case | Before | After |
|---|---|---|
| a comment in grid-app/src/camera.rs (crate) | 372 s, of it 169 s lock wait (tests 181 s, Clippy 16 s) | 145 s, no wait (Clippy 22 s, tests 120 s) |
| a Clippy error in grid-app (crate) | failed after 291 s (110 s wait; tests 169 s first, then Clippy) | failed after 356 s, of which 344 s waiting for one lock; Clippy itself 10 s |
| a comment in grid-world/src/lib.rs (full) | 355 s: tests 218, Clippy 30 (9 s wait), build 37 (12 s wait), identity 18, soak 49 | 340 s: Clippy 62 (37 s wait), build 29, identity 17, tests 181, soak 48 |
| the same two commits rebased onto a docs-only commit | (as above) | 2 s each: sanity only, the cached pass named |

So on a quiet PC the gate's own work is about 2.5 min (crate) and 5 min (full); the coordinator's
averages of 10.8 and 24.5 min were mostly lock waits and a loaded PC, which the single hold and
the cache cut directly.

### Helper machine for push gates

A gate can run its heavy steps on another machine (F1711). `C:\cargo-build\gate-helper.json` names a
helper program with its arguments; it is private to the PC and optional. prepush calls it as

- `probe`: exit 0 when the machine is ready;
- `run gate|pre STEPS OUT`: run the steps (`name<TAB>kind<TAB>command` per line; kind cargo, render
  or soak) on this checkout's working tree and write `OUT/<name>.log` and `OUT/<name>.rc`;
- `cancel OUT`: stop that run.

The compile, test, render smoke and soak steps then run there, without this PC's build and gpu
locks. The identity check stays here, because `tools/identity.tsv` holds Windows hashes; it runs at
the same time. A missing result fails the gate.

Every gate and precheck on the helper also runs CI's Linux Clippy, `cargo clippy --release --workspace
--all-targets -- -D warnings` (`clippy-workspace`), beside the builds and the tests. Cargo checks only the
changed crates and the ones that depend on them. The helper runs a `clippy-*` step in its own target
folder, since cargo locks a target folder for one command; when it fails, the helper ends the
running build and skips the rest, and the push stops with Clippy's findings. Code that only
Windows or Android compiles is not seen there: CI's other two Clippy jobs check it after the push. A gate on
this PC runs no Clippy, as before (F1462).

The whole gate stays on this PC when:

- `-Local` or `GRID_GATE_HELPER=0` is given, no helper is configured or it does not answer;
- the change touches dependencies, manifests, build scripts, the toolchain or `.cargo`;
- it touches a sound, input or force feedback file;
- a changed function holds Windows-only code (`cfg(windows)`, `not(unix)`, `windows::`), or a `mod`, an
  `impl` or a file around it is Windows-only. `tools/windows_reason.py` reads the Rust text for this, so a
  changed test beside a Windows-only test does not count, nor does a comment. Without a clear answer
  (no Python, git fails, text that does not parse) the gate stays here. Self-test:
  `py -I tools/windows_reason_test.py`.

Of the last 72 pushes that changed code, 48 would have used the helper. The price: an error that
only Windows shows, in code none of these rules names, can reach main. CI still runs Windows
Clippy after every push, and the coordinator runs `prepush -Full -Local` on main once a day.
Helper passes are recorded with ` @helper` in the command, so they never replace a local step.

Two render tests pass on Linux and then crash at process exit, while the NVIDIA driver still
compiles shaders on its own threads. The helper counts a test as passed only when it printed
`test result: ok` before such a crash, and the step's status names it.

### Order, one lock hold and the pass cache (F626)

The coordinator's count of 81 prepush runs over 21–27 October: full tier 40 runs, 24.5 min on
average of which 14.5 min waiting for the build lock; crate tier 34 runs, 10.8 min of which
6.4 min waiting; 20 of 74 failed, half of them in Clippy, which ran after 7–12 min of tests.
Three changes, none of which drops a check:

- **Cheap checks first.** Steps run sanity, Clippy, (full: race/soak build and the identity
  check), the tests, (full: `grid-soak quick`). A Clippy error now fails in about 20 s instead of
  after the tests.
- **One lock hold per gate.** prepush takes the build lock once, before Clippy, and keeps it
  through the tests; it gives it back before `grid-soak quick` (no build, minutes of run time) or
  as soon as a step fails. Before, it queued again for every cargo step, so a gate could wait
  behind other sessions three times (B3 above: 0 + 9 + 12 s; in the coordinator's runs up to
  40 min). The queue stays first come first served, so each gate counts as one job.
- **Pass cache.** A gate that passes writes a record to `C:\cargo-build\prepush-cache\<key>.json`
  (machine-wide). The key is a SHA-256 over: the tier and its crates, the step commands,
  prepush.ps1 itself, `rustc -vV`, `~/.cargo/config.toml`, the GRID_* paths and the size and time
  of the private inputs, and the git tree entry (mode, blob, path) of every working-tree file
  (tracked, modified, untracked) outside documentation. "Documentation" is `docs/`, `log/`,
  `*.md` outside `crates/`, `.github/` (only GitHub runs the CI workflow), `android/` except grid-import's settings.ini, `*.cmd`, LICENSE,
  .gitignore and the `tools/` files that no Rust code outside comments names; everything else
  is in the key: all of `crates/` (including its Markdown), `settings/`, Cargo.*,
  rust-toolchain, `.cargo/`, .gitattributes, `tools/identity.tsv`, unknown paths. The key covers
  the whole tree, not the diff, so a pass never carries over to other upstream code. A later run
  with the same key (after a rebase onto docs- or log-only commits, after `log_entry.py check
  --fix` renumbered an entry, or in another checkout of the same code) runs only sanity; its
  summary names the run it relies on (time, `local/prepush/…` folder, HEAD and base). The key is
  taken again at the end and the pass is not recorded when files changed during the run.
  `-NoCache` runs everything; `-Plan` shows the key and whether a pass exists (1.4 s for 600
  paths). Records older than 30 days are deleted.

grid-app's slow tests: on 27 October (nothing to compile, the PC otherwise idle; per-test times
from libtest's `--report-time` in this worktree's `local/prepush-speed/timings/`) the 297 grid-app
tests took 100 s wall but 438 s of summed test time: the run was as long as its longest test,
`a_flashback_resumes_the_race_tick_for_tick_on_every_circuit` (93–99 s, a loop over the 11
circuits). The whole workspace took 159 s (grid-app 94, grid-tools 50 with 504 s summed over 20
threads, everything else 15). The three per-circuit loops (flashback on 11 circuits, retire on
10, replay frames on 4) are now one test per circuit (a macro per file; a compile-time assert
makes a new entry in `route::CIRCUITS` fail until the flashback test gets one): grid-app 70.5 s
wall instead of 100.3 s, peak memory 3.6 instead of 2.8 GiB, all 319 tests pass. Running side by
side, the race tests slow each other (summed test time 1065 s), so the gain is 30 %, not the 3x
the longest test suggested. Every tier, the build gate and update_prototype run the full set as
before.

Not done: mapping the grid-app tier to the tests of the changed modules. Every slow test builds a
race through `pause_menu::race_tests::race_app_with` and the root module's `drive_tick`, and
main.rs names all of grid-app's modules, so a module-level map sends every change to all slow
tests; a finer map needs a call graph of main.rs (5,400 lines, Bevy systems, inherent impls in
other modules) that regex parsing cannot give safely. With the split it could save at most about
60 s of the crate tier.

### Pushing to main (push_main.ps1)

A gate used to test the base it had been rebased on before it queued for the build lock. When
another session's code commit reached main during that wait, `log_entry.py check --fix`
renumbered the entry, the key changed and the whole gate ran again. `tools/push_main.ps1` does
the AGENTS.md push flow in one command and takes the push lock before the rebase:

```
powershell -NoProfile -ExecutionPolicy Bypass -File tools\push_main.ps1          # rebase, check, push
powershell -NoProfile -ExecutionPolicy Bypass -File tools\push_main.ps1 -DryRun  # everything but the push
powershell -NoProfile -ExecutionPolicy Bypass -File tools\push_main.ps1 -NoBatch # this commit's gate alone
```

0. Precheck (F994 item 5), once, before any queue: `prepush -Precheck` runs sanity and the
   changed crates' own Clippy and tests (see "Why full gates failed" below). A failure stops here
   without queue time. It does nothing for the docs and crate tiers (the gate is the same work)
   or when a recorded pass covers it; `-NoPrecheck` skips it.
1. fetch, rebase onto origin/main; a stop on `log/` or `PROJECT_LOG.md` is resolved with
   `log_entry.py check --fix`, one on `docs/FIDELITY_BACKLOG.md` or `docs/re/symbols.tsv` row by
   row with `backlog_merge.py` or `symbols_merge.py` (below); any other conflict aborts the rebase
   and fails. Then new backlog rows and new entries (`log/new-<slug>.md`) get their numbers, and
   taken numbers are replaced (below); the result is amended into HEAD as the owner, and the
   placeholders or old numbers in the commit message are replaced.
2. `prepush -Plan`; when cargo steps will run (tier crate and up, no cached pass) it takes the
   push lock (twice the tier limit + 60 min) with priority and goes back to 1. While it waits,
   its commit is listed in the merge queue. When step 1 then stops because main changed the same
   documentation, the lock goes to the next session at once and this checkout keeps its place in
   the queue (below).
3. Merge queue (item 7): the holder cherry-picks up to `-BatchMax` (3) queued commits of other
   sessions onto its own (their entries numbered as in 1) and runs one gate for all of them.
4. `prepush -NoFetch -Priority`: the build lock while compiling, the gpu lock while testing,
   both queued before every ordinary waiter (item 3).
5. fetch again; when main moved, keep the lock and repeat with the same batch (at most
   `-MaxRounds`, 5; after a docs-only move the recorded pass covers it, F1731);
   otherwise push HEAD:main before giving the lock back, and write each batched session's
   result.

Every session's code gate runs under the push lock, so while one holds it no other session's
code reaches main and the push goes through on the first round. Docs-only pushes and pushes from
outside the lock (owner pull requests, Codex) can still move main; a docs-only move costs seconds
through the pass cache. A push_main of the old flow holds the build lock for its whole gate
instead; both still see each other's pushes through the round's final fetch. Exit 0 after the
push; the last line is `push_main: PUSHED <head> onto <base> in N s` (or `DRY RUN: …`).

**Merge queue (F994 item 7).** A waiting push_main writes
`C:\cargo-build\push-lock\pending\<ticks>-<pid>.json` (pid and start time, checkout, HEAD,
base, its commits, tier). The holder, after its own rebase, takes the oldest live entries that
have no result yet, fetches their commits from the waiter's checkout when they are not in its
object store, cherry-picks them (`--allow-empty`; a conflict skips that entry), numbers their
log entries and plans again (the tier is the highest of the batch). After the push it writes
`<entry>.result.json` (`pushed`, the new main); the waiter, when it gets the lock, sees the
result, moves its branch to origin/main (`reset --keep`) and reports
`push_main: PUSHED (batched by pid N …)`. A failed batch gate writes `batch-failed` for each
batched entry, resets to the holder's own commit and runs its gate alone; a batch-failed entry
is never batched again and runs its own gate when its turn comes. A waiter of the old flow
writes no entry and is never batched. Cost: a batch of n saves n−1 gates when it passes and adds
one gate when it fails; the precheck stops most failing commits before they queue.
`tools\push_main_test.ps1` (temporary origin, three clones, stub prepush that records its gates)
checks a two-commit batch (one gate, both pushed, the waiter reports the batched push) and the
fallback (a batch with a failing commit: three gates, the good commit pushed alone, the bad one
fails its own gate).

**Backlog numbers at push time.** Nobody picks the number of a new row in
`docs/FIDELITY_BACKLOG.md`. `py -I tools/backlog_merge.py new "Title"` prints a placeholder
(`new-<slug>` with 4 random hex digits); write it into the first cell of the row and mention the
row as `row new-<slug>` in the log entry, docs and commit message. After the rebase push_main runs
`backlog_merge.py number`: each placeholder row gets the next free number (from 550 up; lower
numbers were handed out by hand before) and moves to the end of the table, and the placeholder is
replaced in every file the change touches and in the commit message. A number that main took
meanwhile is replaced the same way: main's row keeps it, the row of the change gets the next free
one, and "row N" is rewritten only in lines the change added. A mention inside a range
("rows N-M") cannot be rewritten safely and stops the push. `prepush -Priority` fails while a
placeholder row is left in the table. Rebase before using placeholders for the first time: a
push_main older than this section does not number them.

**Row conflicts in tables (rows 351, 352).** Two pushes that each append a row to the backlog
conflict on the same lines; one push once needed eleven attempts. When a rebase or a batch
cherry-pick stops on that file, push_main runs `py -I tools/backlog_merge.py resolve`. It reads
the three index stages, merges them again with `git merge-file --diff3` and resolves a conflict
hunk only when it lies in the numbered table (header `| # | area | discrepancy | … |`) and every
line on all three sides is a table row. The hunk is merged by row number: a row that one side
edits is taken edited, and rows the base lacks are added from both sides. Different rows under one
number are kept too, the change's row under a new number (above). Refused: both sides edit one row
differently, a removed row, a conflict in another table or in prose. `docs/re/symbols.tsv` works
the same way with `symbols_merge.py`: rows are matched by address and merged by column, and the
lists in port, doc, entry and conflicts keep both sides' additions; refused is a row whose name,
kind, confidence or comment both sides changed differently. A refusal prints
`<tool>: REFUSED: <reason>`, and push_main aborts the rebase and stops with `conflict in <file>
that <tool>.py cannot resolve: <reason>`: rebase by hand.

**Kept queue place.** A push that waited for the push lock and then stopped on a conflict in
documentation (only `docs/`, `log/` or `*.md` files) writes
`C:\cargo-build\push-lock\tickets\<checkout hash>.json` with its arrival time and gives the lock
back. Resolve the conflict, commit and run push_main in the same checkout within 60 minutes: it
queues with the first arrival time, so it goes before every session that came later. A ticket works
once. A conflict in code writes none, because the new commit needs its precheck again.

Self-tests: `py -I tools/backlog_merge_test.py`, `py -I tools/symbols_merge_test.py` (a few
seconds each) and the `batch`, `backlog` and `ticket` cases of `tools\push_main_test.ps1` (its four
cases run at the same time, about a minute).

**Log numbers at push time (item 4).** `py -I tools/log_entry.py new "Title"` writes
`log/new-<slug>.md` (slug: the title's words, at most 32 characters, plus 4 random hex digits)
headed `Fnew-<slug> Title (date, author).`; `--series G` writes `Gnew-<slug>`. Refer to the entry
as `Fnew-<slug>` (or link the file) until it is pushed. `check` without `--fix` accepts such
files (it notes that each gets its number at push) but fails on the placeholder bullet or a
header without the token. `check --fix` (push_main step 1) gives each the next free number,
writes `log/F<nnnn>.md`, deletes the new- file, replaces the token and the link in every file the
change touches (BOM and CRLF kept), stages all of it and prints
`numbered Fnew-<slug> -> F<n>: log/F<nnnn>.md`. Two sessions no longer take the same number, so
the rebase conflict on `log/` and the renumbering of mentions disappear. An old push_main still
works: its `check --fix` call numbers the file and its amend commits the staged result.
Only new- files that git tracks (staged or committed) are checked and numbered. An untracked
draft, such as a session's entry for its next item, gets the note "not tracked by git ... left
unnumbered", and push_main stages only the files `check --fix` created, so the draft stays out of
the pushed commit (F1118; both self-tests cover it).
`new --numbered` (or `--number N`) keeps the old behaviour. Self-test:
`py -I tools/log_entry_test.py`.

A number can still be taken twice: once push_main has numbered an entry, the number sits in the
commit, and when main moves before the push (another round, a batch, a reboot) another session
may push the same number. The next round's `check --fix` then moves the entry to a free number
(`renumbered F<a> -> F<b>`). Since F1351 that move also rewrites
F<a> and its file link to F<b> in the lines this change added to the files it touches, and stages
them (`replaced F<a> with F<b> in <file>`); lines already on main may mean main's F<a> and only
get a note. Before, every mention got only a note, so the docs kept the first number (the class
brake-line entry was numbered F1278 and pushed as F1291, and six docs still said F1278; F1292
fixed them by hand). The self-test's `renumber` case covers this.

### Why full gates failed (F994 item 5)

Data: every prepush `summary.md` under C:\Dev, the Codex worktrees and E:\DRIG-local (512 runs),
20–27 November 2026: 35 full gates, 23 passed, 12 failed (crate tier 86 passed, 17 failed;
docs 34 and 7). The 12 failures:

| Failed step | Count | Where |
|---|---|---|
| clippy-workspace | 4 | grid-app 3, grid-formats 1 |
| test-workspace | 6 | all in `grid-app --bin grid-app`: the test binary crashed 3 times (STATUS_STACK_OVERFLOW twice, STATUS_ACCESS_VIOLATION once), `bin_buffers_follow_scene_changes`, `adpf::tests::target_from_env`, `mobile::tests::test_apps_get_the_large_stack_compute_pool_before_any_test` |
| sanity | 2 | an unmerged file left by a rebase; a stale log index |

- They came from three checkouts working on render changes (6, 5 and 1 failures): the same
  change was gated again and again, each time a full gate with up to 45 min of tests.
- Why full: 8 only because of `third_party/` patches (bevy_render, bevy_pbr, wgpu-core), 3
  because of those plus Cargo.lock/Cargo.toml, 1 because of grid-formats' lib.rs. None touched
  the simulation.
- 10 of the 12 failed in the changed crate's own Clippy or tests, which the crate tier runs in a
  median 397 s against 1310 s for a full gate, and the 2 sanity failures take seconds.

Changes: item 2 sends such patches to the crate tier [grid-app]; push_main runs
`prepush -Precheck` before it queues for the gate. Precheck runs sanity, then (since F1462 Clippy only with `-Clippy` or for a crate without tests) the
tests of the changed crates only (paths under `crates/<name>/` and the members a dependency
change reaches; grid-app and grid-formats as in the crate tier, grid-tools `--lib --bins`,
grid-world `--lib`, grid-probes Clippy only), without priority, and records its pass, so the
gate later skips those steps through the pass cache. It does nothing when the gate's tier is
docs or crate (the gate is the same work), when a recorded pass covers it, or when no crate
changed. Sessions should still run `cargo td -p CRATE` while working (AGENTS.md "Check levels").

### Build lock

The PC is memory-bound, so by day cargo builds run one at a time across all checkouts; while
the owner sleeps the build lock admits 2 (at most 3) holders under a memory guard (build slots
below).

**Three locks (F994 items 1 and 3).** The build lock used to cover a gate's test runs and
every A/B measurement too, so sessions waited for minutes of test execution that needed no
compiler. Now `build_lock.ps1` has three locks, each with its own folder (lock, queue,
holds.log): `build` (`C:\cargo-build\build-lock`; compiling: build, check, clippy, doc,
`cargo test --no-run`), `gpu` (`C:\cargo-build\gpu-lock`, `-Gpu` on the wrapper,
`Enter-BuildLock -Kind gpu`; test runs, the render smoke, captures, A/B and timing runs) and
`push` (`C:\cargo-build\push-lock`; push_main's rebase..push). Lock order is push → build → gpu;
a holder of a later lock that asks for an earlier one is refused, so no two holders wait for
each other. prepush compiles each test step with `cargo test … --no-run` under the build lock and
runs it under the gpu lock, so another session compiles while a gate's tests run. A measurement
that must not overlap a compile adds `-Exclusive`: it waits for its turn in the gpu queue holding
nothing, and takes every build slot and then the gpu lock only when it is first there and the gpu
is free (`Enter-BuildLockExclusive`). Before 22 December 2026 it took the build slots first and
kept them idle while another run used the gpu. While it waits for running builds to end, gpu
waiters behind it wait too. Without `-Exclusive` the
release line and the gpu `holds.log` say how many seconds of the hold overlapped a build-lock
hold. `-Priority` (push gates) queues before every ordinary waiter; a holder is never
interrupted, and old clients sort priority entries first too. `-Status` prints all three.
`tools/build_lock_test.ps1` covers the gpu lock, priority order and the lock order. Its two
halves (`-Part limits`, `-Part slots`) can run at the same time.

**Long gpu runs let a push gate go first (F1668).** A priority
gate that will need the gpu leaves a reservation in the gpu lock folder while it still compiles.
A gpu run with a hold limit above 10 minutes, or an exclusive one, does not start while a live
reservation exists; it says which gate it waits for. It gives way once per wait, so a row of
gates cannot starve it. Short runs start as before, a running measurement is never interrupted,
and a reservation of a dead process counts for nothing. `-Status` lists reservations.

**Precheck tests go before ordinary gpu runs (F1676).** The gpu step of a precheck queues with
priority, like a push gate's: it takes minutes (median 3.2, p90 10.5 over two days), and a
finished change waits for it before it can enter the push queue.

**Short gpu runs pass a draining exclusive run (F1670).** An exclusive run
that is first for the gpu waits until the running builds end. Meanwhile runs with a hold limit up to
10 minutes, push gates and prechecks pass it; longer ones stay behind it. It keeps its place in both
queues and takes the gpu next once it has the build slots.

**Full speed (F1668).** Windows may move background processes to
the efficiency cores and leave the performance cores idle (EcoQoS power throttling). On
22 December 2026 this made builds and tests 5-15 times slower for hours; it comes and goes. A process can opt out, but its
children do not inherit that, so `tools/full_speed.ps1` runs once per machine, started by the
first lock request, and opts out every process whose executable lies in a DRIG checkout, the
build dir, cargo, rustup or the Android NDK. It changes no Windows setting and ends after
30 minutes without such a process. `GRID_FULL_SPEED=0` keeps a lock request from starting it;
`tools\full_speed.ps1 -Status` shows its state.

**Quiet mode (F1668).** For using the PC for something else, such as
a game, while work goes on:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File tools\build_lock.ps1 -Quiet on
```

It lasts 6 hours (`-Hours N` changes that) or until `-Quiet off`. The same watcher then keeps
DRIG's builds and tests on the efficiency cores, in the idle priority class so that they yield
to whatever else Windows runs there ([entry](../log/F2063.md)),
the build lock admits one build, and no long or
exclusive gpu run starts. The short gpu tests of a push gate still run, and a gpu run that had
already started goes on. Work is much slower meanwhile, so hold limits (for a hold
that starts in quiet mode) and prepush's step limits are three times as long. The
slot and gpu rules hold only in checkouts that have this version of the script; the efficiency
cores apply to all. The playable build of the main checkout (`target\release\grid-app.exe`) keeps its full speed.

An exclusive measurement excludes other cooperating jobs, not CPU work elsewhere on
the machine. On Windows compare `cpu_other` across driving windows as well as `cpu_load`
and focus. Both are CPU seconds per wall second: `cpu_load=3 cpu_other=12` means about
three logical processors busy in the game and twelve elsewhere. The latter includes
system work; it neither identifies programs nor measures GPU use. It is absent without
two valid samples or on a machine with multiple processor groups. Avoid comparing
FPS across substantially different background loads. `py -I tools/frame_dips.py LOG`
shows both fields for the slowest windows. See [the matched CPU comparison](GRAPHICS_AA_COST.md#checking-the-apparent-cpu-slowdown-q62).

**A build waits for the gate of its own checkout (F1671).** While push_main of a checkout
holds the push lock, or its gate or precheck tests hold the gpu or wait for it, an ordinary build
from the same checkout waits outside the queue. It would replace the gate's test programs. Work on
the next change in the meantime, or build it in another checkout.
An outer limit around push_main (`timeout N`) also counts its wait in the queue: use 43200 s or
more. The gate steps and the push lock have their own limits.

**One queue entry per checkout (owner, 15 December 2026).** On 15 December the build queue
held 17 waiters, several from one checkout that compiled every experiment variant as its own
build; over the previous day one external agent made 69 holds of about 6 minutes each. AGENTS.md
now asks for one build per batch of ready changes (variants behind a runtime switch), and
`Enter-BuildLock` enforces part of it: an ordinary build waiter whose git checkout (the nearest
folder upward with a `.git` folder or file, `Get-BuildLockCheckout`; the record's `checkout`)
already has an entry in the build queue does not queue; it prints `waiting ... outside the
queue: this checkout already has a queued build` and queues once that entry has left (acquired
or gone). Two waiters of one checkout that queue at the same moment are settled by name: the
later entry steps out again. `-Priority` (push gates) and `-AllSlots` waiters, the gpu and push
locks, and folders outside a checkout are exempt; a checkout may still hold a slot and have one
waiter. An external agent's checkout follows the cap only once its copy of `build_lock.ps1` is
updated. `build_lock_test.ps1` case `checkout-cap` covers it.
`tools/build_lock.ps1` holds `C:\cargo-build\build-lock\lock` open without write sharing for
the duration of a build; Windows closes the handle when the holder dies, so a crash never leaves
a stuck lock (a leftover file of a dead pid is reported as stale and taken over). Waiters queue
in `C:\cargo-build\build-lock\queue\` first come first served (entries of dead pids are
dropped) and print their queue position and the holder (pid, purpose, checkout, minutes).
Records go through `ConvertFrom-BuildLockJson`, which turns the DateTime values PowerShell 7's
ConvertFrom-Json makes of ISO strings back into the written strings: before, every record looked
dead under pwsh (which Codex runs scripts under), and a pwsh waiter deleted every live entry, its
own included, 52,794 times in five minutes on 3 December; a requeue that hit a pending delete then
failed with access denied and killed a push_main. A waiter never deletes its own entry; an unreadable entry
older than 10 s is dropped only when the pid in its name (`<ticks>-<pid>.json`) is gone; entry
writes retry for up to 5 s on an I/O or access error; and the watchdog and `.ps1` commands always
start Windows PowerShell 5.1 (`$PSHOME` of pwsh has no powershell.exe). A waiter whose entry was
removed anyway writes it again (history event `requeued`). Queue and slot files are deleted through
`Remove-BuildLockFile` (F1315): under PowerShell 5.1 Remove-Item threw a terminating error when
another waiter had removed the same stale entry first, whatever `-ErrorAction` said; the throw
ended that waiter, its entry went stale, and the race repeated until on 10 December the queue
lost the waiters of seven checkouts within three seconds. Only the process that removed an entry
writes its `dead-in-queue` history line.
prepush.ps1 takes it once per gate, from Clippy through the tests (F626), update_prototype.ps1 for its tests and build,
build_android.ps1 around cargo ndk and Gradle, release_playable.ps1 around each APK build, and
build_gate.ps1 for the perf phase (so locked builds wait instead of disturbing the CPU timing;
after `-PerfWaitMinutes` perf runs without it and a case over budget is `noisy`). A child script
under a holder (GRID_BUILD_LOCK = the holder's pid) runs without queueing behind it. Builds
started outside the lock are not stopped; the holder lists the cargo/rustc processes and the
grid-app.exe, grid.exe, cargo test binaries (`name-<16 hex>.exe`) and apitrace processes that
run outside it. build_seed.ps1 takes no slot (its 2-h build would block every session) but holds
the build lock at 1 slot while it runs (`Enter-BuildLockSingle`, a record in `single\<pid>.json`).

Ad-hoc builds through the lock (the exit code is the command's, 124 after a timeout):

```
powershell -NoProfile -ExecutionPolicy Bypass -File tools\build_lock.ps1 cargo build --release -p grid-app
powershell -NoProfile -ExecutionPolicy Bypass -File tools\build_lock.ps1 -HoldMinutes 240 cargo run --release -p grid-tools --bin grid-soak -- long
powershell -NoProfile -ExecutionPolicy Bypass -File tools\build_lock.ps1 -Status
```

**Build slots (night mode, 2026-12-09).** The owner asked for 2-3 parallel builds while he
sleeps. The build lock has up to three slot files: `lock` (slot 1, the only file older copies of
the script know), `lock.2` and `lock.3`. Each holder keeps its own file open exactly like `lock`
before, so a crash still frees its slot at once and a dead pid's record in any slot file is taken
over (history `dead-holder-cleared`, field `file`). The slot count:

- day: 1 slot;
- night-auto: inside the automatic window (default 00:00-12:00 local time) `night_slots`
  (default 2, never more than 3);
- night-manual: `build_lock.ps1 -Night on [-Hours N] [-Slots N]` writes `night.json` in the build
  root with an expiry, by default the next 12:00 (end of the window), else N hours from now;
  `-Slots` is 1..3;
- `build_lock.ps1 -Night off` ends night mode at once and keeps the automatic window off until
  the next 12:00, so the rest of that morning runs one build at a time. Holders already running
  keep their slots and are never interrupted; new admissions follow the new count;
- while a build_seed runs (`single\<pid>.json` with a live pid): 1 slot, whatever the mode.

The coordinator runs `powershell -NoProfile -ExecutionPolicy Bypass -File tools\build_lock.ps1
-Night on` when the owner says he is going to sleep, and `... -Night off` on his first message in
the morning (owner, 2026-12-09 23:05: night mode ends at 12:00 or at his first morning message,
whichever comes first). The automatic window covers a night without that message. Optional
`slots.json` in `C:\cargo-build\build-lock` changes the defaults: `night_slots`, `night_start`,
`night_end` ("HH:mm"), `min_headroom_gib`, `ramp_minutes`.

Admission keeps the queue first come first served: the waiter at position P (0 = head) may take
a slot when held slots + P < slot count, so nobody behind overtakes the head. A waiter that would
not be the only holder (held + P >= 1) also needs commit headroom (`GlobalMemoryStatusEx`
ullAvailPageFile, the free part of the commit limit) of at least `min_headroom_gib` x (1 + holders
younger than `ramp_minutes` + P): builds that have not reached their peak yet keep their share.
The first slot is never memory-gated. Defaults: 16 GiB, 12 minutes. Measured on 2026-12-09
23:06-00:21 with `tools/build_lock_memsample.ps1` (private commit of each holder's process tree
every 2 s, 15 holders, `local/build-mem/run1/`): three release `cargo build -p grid-app` builds
peaked at 6.9-7.0 GiB 7.0-8.8 min into the hold (a prepush crate gate at 6.9 GiB after 11.1 min,
an incremental one at 2.0 GiB); the largest holders were a perf run at 11.0 GiB and a capture at
8.5 GiB. System commit was 25.4-36.9 GiB of the 66.8 GiB limit with one holder at a time (the PC
has 31.6 GiB of physical RAM; the rest of the limit is page file), so a second build fits the
commit limit with room to spare, a third one usually only after the others passed their peak.
The 16 GiB per extra build covers the largest holder seen plus a margin; `ramp_minutes` covers
the time to the peak. The guard watches commit, not physical memory: three builds at their peak
can still page. The head tries slots 1..N; a later waiter tries
N..2 only, so it never takes `lock` from an old-client head. An old-version waiter (a queue entry
with neither `lock_format` nor `all_slots`, written by a copy of the script from before the build
slots) can only ever take `lock`, so a waiter may pass old-version waiters ahead of it, never a
new-version one, into slots 2..N: it needs held slots 2..N + new-version waiters ahead < N - 1,
and the memory guard still counts every waiter ahead. Before this (2026-12-10 morning) one Codex
waiter at the front kept slot 2 empty all night while four new waiters queued behind it. `-AllSlots` (and, once first for the gpu,
`-Gpu -Exclusive` and build_gate's perf phase) waits at the head until no slot is held, then opens every slot file
at once; every waiter behind it waits (`behind an all-slots request`), so a measurement still
runs on a machine without compiles. The gpu lock and the push lock stay single.

`-Status` starts with `build_lock: mode MODE, N slot(s) until TIME (note); commit headroom X GiB,
memory guard Y GiB per extra build` and prints one `held by` line per holder with `[slot n]` or
`[all slots]`; `-Night on|off` prints the new mode and its expiry and writes `night-on`/`night-off`
to history.jsonl. cap_build_dirs.ps1 protects the build dirs of every holder, lock_front.py and
lock_board.py read all slot files. `tools/build_lock_test.ps1` injects the clock
(`GRID_BUILD_LOCK_TEST_NOW`) and the headroom (`GRID_BUILD_LOCK_TEST_HEADROOM_GIB`), both honoured
only under `GRID_BUILD_LOCK_ROOT`, and covers day/night slots, the memory guard, all-slots waits,
-Night on/off and expiry, the build_seed reservation and a stale `lock.2`.

Mixed versions: queue entries and slot records only gained fields, so old waiters keep working.
An old copy of the script (a checkout not yet rebased, Codex, the main checkout's hourly
cap_build_dirs task) sees only `lock`: an old waiter takes slot 1 only at the queue head, and an
old cap_build_dirs does not protect the build dir of a slot-2/3 holder until that checkout
updates. An old client by day may take `lock` while a night holder admitted earlier still runs
in `lock.2`; that overlap ends with the night holder.

**Hold limit (F888, 2026-11-23).** One prepush full
gate held the lock for more than 172 min because a grid-app GPU test hung, and every session
queued behind it; a leftover `grid_app-<hash>.exe` also kept a timing script's open-ended wait
busy. Every hold now has a limit (`-HoldMinutes`, on the wrapper and on `Enter-BuildLock`; 0 or
less is refused, there is no unlimited hold):

- At acquisition the holder joins a named Windows job object, so every process it starts, and
  their children after the parent exits (cargo's test binaries), are members. A detached watchdog
  (`build_lock.ps1 -Watchdog`, not a job member) waits until the deadline plus `-GraceSeconds`
  (default 120). If the same holder (pid, its start time, the acquisition time) still holds the
  lock then, it kills the job's members, the holder's descendants and the processes started after
  the acquisition from the checkout's target or build dir (also the holder itself), appends a line
  to `timeouts.log` in the lock root and so frees the lock.
- Cooperative holders stop first. The wrapper and prepush run their commands through
  `Invoke-BuildLockProcess`, which kills the command's job members at the deadline and returns
  124; the wrapper prints `build_lock: TIMEOUT … exit 124` and logs the hold to `timeouts.log`.
- `Exit-BuildLock` stops the watchdog, kills leftover cargo test binaries of the job (and names
  any other survivor) and appends the hold (purpose, checkout, minutes, limit) to `holds.log`,
  the data for future limits.
- `-Status` prints the held time and the limit and marks a holder past its deadline as
  `OVER LIMIT` with the watchdog's state.
- A nested holder (GRID_BUILD_LOCK set by a live ancestor) runs under the ancestor's limit.
- `GRID_BUILD_LOCK_ROOT` moves the lock root, for tests only.

Limits, about twice the longest passing run of each kind (225 prepush `summary.md` files in four
checkouts and 334 pass-cache records, read 2026-11-23; lock holds exclude queue waits):

| Holder | Longest passing hold | Limit |
|---|---|---|
| wrapper default (ad-hoc cargo) | unseeded release build 1607 s | 55 min |
| prepush crate tier | 1925 s (n = 57, median 397 s) | 65 min |
| prepush workspace / full tier | 1636 s (full n = 13, median 1310 s) | 55 min |
| update_prototype.ps1 | 1797 s (n = 65) | 60 min |
| build_android.ps1, release_playable.ps1 APK | 1617 s (n = 58) | 55 min |
| build_gate.ps1 perf phase | 437 s | 15 min |

prepush also gives every step but sanity its own deadline (at least 10 min, capped by the gate's
hold): clippy 20 min (162 s), build-grid-app 40 (868 s), build-race-soak 10 (268 s), identity 10
(88 s), render-smoke 5 (44 s), crate tests 40 (1127 s), test-workspace 45 (1258 s), soak-quick 10
(233 s). A step at its deadline fails as TIMEOUT (exit 124): the verdict names the step, quotes
libtest's "has been running for over 60 seconds" lines and the last 15 log lines, writes them to
`summary.md` and `timeouts.log`, and the gate gives the lock back. Long jobs (soaks, captures)
pass an explicit larger `-HoldMinutes`.

`tools/build_lock_test.ps1` checks all of this against a temporary lock root (never the real one)
and prints one verdict line: wrapper timeout with an orphaned grandchild (no survivors, exit 124,
a `timeouts.log` line, lock free), a normal command, a nested holder, the watchdog of a holder
that ignores its limit (`-Status` shows OVER LIMIT first), a prepush-like step timeout, and
`queue-robust`: a pwsh-shaped record (DateTime `pid_start`) counts as live once normalised, the
own entry and an unreadable entry of a live pid survive `Get-BuildLockQueue` while one of a dead
pid is removed, and an entry write during a pending delete (a plain write fails with access
denied) succeeds once the other handle closes.


**Lock board and hold history (F1051, 2026-12-01).** The owner wanted to see who holds each lock,
who waits, and how earlier holds ended. Each lock root now has `history.jsonl`, one JSON event per
line, written by `build_lock.ps1` (append with read sharing; `holds.log` and `timeouts.log` are
unchanged):

| Event | Written by | Fields besides id, kind, pid, purpose, worktree, limit |
|---|---|---|
| `queued` | `Enter-BuildLock` after its queue entry | `queued_utc`, `priority` |
| `acquired` | `Enter-BuildLock` | `wait_s`, `started_utc`, `deadline_utc` |
| `requeued` | `Enter-BuildLock` that found its queue entry removed and wrote it again | none |
| `released` | `Exit-BuildLock` | `hold_s`, `wait_s`, `exit_code`, `outcome`, gpu `build_overlap_s` |
| `left-queue` | `Enter-BuildLock` giving up (`timed-out-in-queue`, `left-queue`), or a waiter that drops a dead entry (`dead-in-queue`) | `wait_s`, `note`/`cleared_by` |
| `killed-at-limit` | the watchdog | `hold_s`, `killed`, `lock_free` |
| `dead-holder-cleared` | the next holder that finds a dead holder's lock | `hold_s`, `cleared_by` |

`id` (`kind-pid-ticks`) ties the events of one hold together. `Exit-BuildLock $lock [exit code]
[-Outcome x]` decides the outcome: an explicit outcome, else `ok` (exit 0), `failed` (other exit
code) or `released` (no code given; the scripts that do not pass one). The wrapper passes the
command's exit code and `killed-at-limit` after its own timeout; prepush passes `ok`/`failed`/
`error`; push_main passed `next-round` until 23 December 2026 when origin moved, and passes
`ok`/`failed`.

`tools/lock_board.py` reads all three roots and never writes, deletes or opens a lock for writing:

```
py -I tools/lock_board.py              # page on http://127.0.0.1:8765/, refreshes every 3 s; Ctrl+C stops it
py -I tools/lock_board.py --text       # prints once: holders, queues, the last 24 h (--hours, --limit)
py -I tools/lock_board.py --json       # the same state as JSON
```

The page shows a card per lock (holder, purpose, checkout, time held against its limit with a
bar, `stale` when the holder died without releasing, `over limit`, the queue with positions and
waits) and the history table with filters for lock, outcome, checkout, text and the last 3 h to
7 days. A hold without a terminal event is `holding`/`queued` while its process (pid and start
time, checked with OpenProcess/GetProcessTimes) lives, otherwise `abandoned`. Holds from before
this change, and those of clients in other checkouts that still run an older `build_lock.ps1`,
come from `holds.log` as `released (outcome unknown)`, or `killed-at-limit` when a `wrapper:` line
in `timeouts.log` for that pid precedes the release by under 5 min; a `watchdog:` line without a
matching event is a `killed-at-limit` row too. Self-tests: `py -I tools/lock_board_test.py`
(synthetic roots, fake process table) and the `history` case of `tools/build_lock_test.ps1`.

**Disk cap on acquisition (owner, 7 December 2026).** When a build, gpu or push lock is
acquired (not a nested hold) and `C:\cargo-build\cap-build-dirs\stamp` is older than 30 min,
`Enter-BuildLock` rewrites the stamp and starts `tools\cap_build_dirs.ps1 -Apply -Quiet` as a
hidden detached process, before the holder joins its job object (so the cap run is never killed
with the job). The holder pays one file check, and at most every 30 min one `Start-Process`;
it never waits for the cap run. The cap run keeps the build dirs of every live lock holder and
queue waiter. It is off under a test lock root (`GRID_BUILD_LOCK_ROOT`) and with
`GRID_BUILD_CAP=0`. The hourly scheduled task "DRIG cap build dirs" covers cargo runs outside the
lock. Rules and numbers: docs/DISK_USAGE.md section 9, "Size cap".

### Release (coordinator)

`tools/release_playable.ps1`, in the main checkout only (it never pushes; the main checkout holds
Codex's unpushed graphics commits):

```
powershell -NoProfile -ExecutionPolicy Bypass -File tools\release_playable.ps1 -DryRun   # preflight + plan
powershell -NoProfile -ExecutionPolicy Bypass -File tools\release_playable.ps1           # release
```

Preflight refuses a linked worktree (`-AllowWorktree` for tests), tracked changes, a merge with
origin/main that `git merge-tree` reports as conflicting, a running prototype or portable copy,
and missing private inputs. Then: merge origin/main as the owner with the usual "merge:
origin/main (Fa-Fb) into Codex's local main for the playable rebuild" message (`-NoMerge`);
`tools/update_prototype.ps1` (`-NoPrototype`); optionally `tools/build_gate.ps1` (`-Gate`; a
failure stops before the copies); the exe, changed `settings/*.ini` and non-Graphics launchers
into `local/portable/GRID-Reassembly/` (`-NoPortable`); the private profile APK from a temporary
detached worktree of origin/main in `local/release/apk-src-<rev>`, named
`grid-<rev>-bundled-PRIVATE-profile-debug.apk` in `local/android/apk/` with its manifest (the
bundled play APK `…-PRIVATE-drift-nurburgring-debug.apk` only with `-PlayApk`: the owner no
longer tests it on the phone, 2026-12-15), after which its build dir is pruned
(`prune_build_dirs.ps1 -ForWorktree`) and the worktree removed (`-NoApk`, `-PlayApk`, `-NoProfileApk`,
`-KeepApkWorktree`), and once every new APK is in place the other `*.apk` files in
`local/android/apk/` are deleted, their `.json` manifests kept (owner, 2026-11-02: old APKs go
when new ones are built; a failed build keeps them); the APK test-order text (new names and sizes, the "updated" time, the upper
end of the F range, and the previous revision in the no-data-copy lists when the bundle version
is unchanged; the feature summary stays manual; `-NoTestOrder`); and a draft log entry in
`local/release/<time>.md` (revisions, merged F range and commits, exe sha256, APK sizes and
sha256, bundle version, step times) with the step logs in `local/release/<time>/`.
Since F539 the profile APK carries the drift-nurburgring bundle, like the normal APK (`-ProfileEvent`; earlier releases used the Donington bundle, docs/ANDROID.md "Profile APK").

**Publishing on GitHub.** The coordinator prepares a draft release (annotated tag pushed, notes,
files, `SHA256SUMS.txt`) and publishes it with one command, never with the button on the web page or
a bare `gh release edit`, because the progress figures and pictures can only be measured on this PC
and must follow every release (owner, 25 December 2026):

```
powershell -NoProfile -ExecutionPolicy Bypass -File tools\publish_release.ps1 -Tag v0.1.5 -DryRun   # checks everything, changes nothing
powershell -NoProfile -ExecutionPolicy Bypass -File tools\publish_release.ps1 -Tag v0.1.5           # publishes, then measures and pushes
```

It checks the tag and the draft's files, publishes, then runs `tools/progress_update.ps1 -Scenarios`,
which refreshes `docs/progress`, the figures in docs/PROGRESS.md and the README's Progress section
(docs/PROGRESS.md section 7, F1038). If the second half fails, run the same command again: a public
release is left alone. The items of `docs/progress/features.tsv` whose backlog rows have closed since
the last measurement are listed before the verdict; check their states, best before the release.
Safety net: every `push_main` asks GitHub for the newest release and prints a banner while it has not
been measured (`tools/progress_report.py --stale`).

Merges that conflict stop the script before anything changes. Since F532 this includes
PROJECT_LOG.md in the main checkout, where Codex's commits still prepend `## Gnnn` entries.
Resolve by hand: keep origin/main's file and turn each local entry into
`py -I tools/log_entry.py new --series G`.

Tested 21 October 2026 on a scratch clone of the main checkout (`-AllowWorktree` not needed;
`-NoPrototype`, a copied exe). Preflight refused tracked changes, an add/add conflict and the
PROJECT_LOG.md conflict of the real main checkout (c8dd04d1 vs 8d0799e1). The full run merged
8d0799e1 (F532), refreshed a portable copy, built both APKs in `local/release/apk-src-8d0799e17389`
(waiting 533 s for the build lock behind a prepush test run), copied and renamed them, pruned that
build dir (5.46 GiB) and removed the worktree. It then rewrote the test-order text: names, sizes,
"updated" time, F455–F532, and a11cddf7de27 added to the no-copy lists because the bundle version
ecd7977054c8 is unchanged. It also wrote the draft. APK step 3318 s: drift 1865 s, profile 1441 s;
the profile then still used the drift bundle, fixed afterwards. Evidence:
`local/release-test-evidence/` of the checks-and-release worktree.

**The seed's Android artifacts did not apply.** Both APK builds in the fresh build dir rebuilt
android-activity and the 30 Bevy crates above it. The cause is android-activity's build script
(cc crate), which tracks `CXX_aarch64-linux-android` etc. The seed recorded them with
backslashes (`C:\Users\…\clang++`, seed built 19.10), while this build and the coordinator's
APK build dir of 20.10 (`11\021f3a9841e698`) have forward slashes. cargo-ndk 4.1.2 builds the
value with `Path::join` from ANDROID_NDK_HOME (backslashes in build_android.ps1).

**Cause and fix (F536).** In `src/cargo.rs`, cargo-ndk 4.1.2 rewrites every value of its build
environment to forward slashes when `MSYSTEM` or `CYGWIN` is set. Git Bash sets
`MSYSTEM=MINGW64`, and a PowerShell started from it inherits that. A/B in a native PowerShell,
same ANDROID_NDK_HOME: `cargo ndk-env -t arm64-v8a --json` gives `C:\\Users\\…\\clang++` with
MSYSTEM unset and `C:/Users/…/clang++` with `MSYSTEM=MINGW64`. `env -u MSYSTEM` in Git Bash does
not help, since the MSYS runtime gives a Windows child MSYSTEM again. The seed was built from a
PowerShell without it, so the releases and sessions launched from Git Bash never matched it.
`tools/build_android.ps1` now removes MSYSTEM and CYGWIN from its own process before cargo ndk.
The paths are then always the seed's backslash form, and the seed needs no rebuild. Build dirs
made from Git Bash before F536 rebuild those crates once more.

Measured on 21 October 2026, both launched from Git Bash (MSYSTEM=MINGW64). Each run used a
fresh detached worktree and a fresh build dir seeded by the script's own `-Android` top-up, and
built the plain APK (`tools\build_android.ps1`):

| Script | Crates compiled | Time |
|---|---|---|
| before (501ff3e4) | 38: android-activity, our 4 crates, 33 Bevy/winit crates | 1375 s |
| after (this fix) | 4: grid-formats, grid-world, grid-tools, grid-app | 385 s |

Evidence: `local/seedtest-evidence/` in the checks-and-release worktree.

## Build gate (F524)

End-to-end checks of the real app that the coordinator runs before every rebuild of the PC
playable, the portable copy and the APKs. Unit tests and `grid-soak` drive the simulation
headless; the gate runs the built `grid-app.exe` itself, so it also sees the audio, rendering,
the launcher profiles and the event menu. It never runs the original grid.exe.

```
cargo build --release -p grid-app -p grid-tools --bin grid-app --bin grid-soak
powershell -NoProfile -ExecutionPolicy Bypass -File tools\build_gate.ps1            # 1-3, 18-24 min
powershell -NoProfile -ExecutionPolicy Bypass -File tools\build_gate_nightly.ps1    # 4, overnight
```

Exit code 0 when nothing unexpected failed. One line per check (`gate_result NAME
pass|xfail|noisy|fail DETAIL SECONDS REASONS`), then `gate_end`. `noisy` is a perf case over budget
while other sessions' compilers ran: not a failure, not verified either; re-run
`tools\build_gate.ps1 -SkipMemory -SkipSmoke` when no build runs. Evidence goes to
`local/build-gate/gate-<time>/`:
`summary.md`, `summary.tsv`, `perf.log` and one folder per app run (its data dir, `stdout.log`,
`stderr.log`, `command.txt`; the memory run also `memory.tsv`); the replay spool
(`replay-cache`, up to 190 MB) is kept only for a failed run.

**How the app runs are driven.** Each run gets its own data dir with `[osd] fps = on` (the
`frame_stats` line every second), `[sound] effects = 0`, `[front_end] show = off` and
`[diagnostics] autopilot = on`, `results_continue = 3`, plus `GRID_AUTOPILOT=1` and
`--drive-ticks`, so the ported AI drives the player's car and nothing touches the desktop's
keyboard or mouse. The windows open minimized. Audio stays on (the decoders and mixer run as in
play, at zero trim), and the gate also mutes every audio session of its own processes in the
Windows mixer. Other grid-app processes (the owner's prototype, other sessions) are never
muted, stopped or counted. Memory is the private bytes (commit) of the process tree, sampled
every second from `Win32_Process`, with its peak. A run is stopped (process tree killed) 2 s after
`drive_script_complete`, at once on "driving paused" or a panic, or at its timeout. The AI
characteristics table comes from `local/` of the main checkout when the worktree has none.

| Part | What runs | Fails on |
|---|---|---|
| 1. perf | `grid-soak perf --budget tools/build_gate/perf_budget.tsv`: one full-field quick seed per track (13; Milan seed 41 is the heavy case), 3000 ticks, alone, before the app runs | CPU time per tick over 1.3x the recorded baseline, or wall p99 over 3x. A case whose scenario changed since the budget (another digest, e.g. after a behaviour commit such as F517) is `changed`: checked at 2x the old baseline only, and the gate prints `gate_perf_rerecord` |
| 2. memory | `tools/build_gate/memory-race.ini`: 12 Lacettis at Donington, 12 laps, for 10 min of driving (`-MemoryMinutes`), stopped on the wall clock. Not the Le Mans 24 Hours: a pile-up there (full-1: 538 prop bodies) drops it to about 1 FPS and 20 ticks/s, and its field had no engine sound before F519. A pile-up can still slow this race too (full-3: 134 bodies, 49.7 ticks/s, xfail); the wall-clock stop keeps the fit at 8 minutes | private bytes growing faster than `-SlopeLimit` 1.0 MB/s (least squares after a 2-min warm-up), plus every smoke check |
| 3. smoke | every `settings/*.ini` (the `launchers/Play GRID*.cmd` launchers; Codex's Graphics launchers are not in it), the race at the original's ultralow and ultra graphics presets (`tools/build_gate/graphics-*.ini`, [GRAPHICS_OPTIONS.md](GRAPHICS_OPTIONS.md)) and once more on a device cut down to a Mali-G68 phone's (`graphics-weak-gpu.ini`, row 494), 60 s of driving each (`-DriveSeconds`), and `menu-default`: `grid-app --menu` with `GRID_MENU_AUTO` (docs/EVENT_MENU.md), i.e. `launchers/Play GRID.cmd`'s default event | an `ERROR` log line; "driving paused"; an audio failure (`decoder_failed`, `bank_failed`, "Engine audio unavailable", or a WARN/ERROR from bevy_audio/rodio/cpal or about failed audio); a panic; an early exit; a timeout; peak RAM (working set) over `-MemoryCapMB` 6144 (owner, 2026-12-08: desktop RAM up to 6 GB is acceptable; 4096 before); peak commit (private bytes) over `-CommitCapMB` 10240 (owner, 2026-12-13, row 280: commit also counts 2.1-2.4 GB of write-combined video-memory mappings that are barely resident, so it has its own, larger cap); average FPS under `-FpsFloor` 10 (gross only: four gate windows share the GPU, and in full-3 a run at 13 FPS kept real time; the sim rate is the real check); sim rate under `-RealtimeFloor` 56 ticks/s (real time is 62.5) |
| 4. front-end-loops | after the queue, alone: `grid-app --menu` going menu → loading → race → loading → menu 8 times in one process (`tools/front_end_loops.ps1`, docs/FRONT_END_FLOW.md section 5); skipped with `-SkipSmoke` | the host's verdict: over 48 MB or 40 handles of growth per race from the middle menu to the last, more threads than the middle menu's + 2, a change in the host's entity count, fewer than 5 menus, or an early exit |

Not covered: the career screen (`launchers/Play GRID Career.cmd`; the career session's unattended
`GRID_CAREER_AUTO` runs), the audio race-start test (car-series session) and Android (F524). The
APKs are rebuilt after the gate passes, but no part of the gate runs them (L12 of
[LEFTOVER_AUDIT_2026-12-02.md](LEFTOVER_AUDIT_2026-12-02.md)).

**Runtime.** full-4 (20 October 2026, F523 + this gate, 4 jobs, one other grid-app open):
1084 s in all, perf 161 s, the memory race and 38 smoke runs 922 s; 52 checks, 0 failed, 4 xfail
(F501 pile-ups). full-3 (other sessions building): 1425 s, perf 401 s. The app runs start only while 4 GB of physical
memory are free (`-MinFreeGB`), so a loaded PC stretches the phase; `-Only REGEX`,
`-SkipPerf`, `-SkipMemory` and `-SkipSmoke` select parts.

**Part 4, the nightly soak** (`tools\build_gate_nightly.ps1`, overnight only, `-Hours` 8,
2 jobs): `repro` replays every private career repro (`local/repro/*/career-race.ini`, 50,000
scripted ticks, `-ReproRepeats` 2), `events` runs every launcher profile at full length (its
laps or time limit; the Le Mans 24 Hours' 720 s first) in rounds with
`GRID_SERIES_SEED = -SeedBase + round` until the deadline, and `soak` runs `grid-soak long`
for `-SoakHours` (0 skips it). It fails like the smoke runs; an event that ends with its results
passes (a race's `drive_race_result`, or for a solo event such as drift the `drive_post_race`
line with `stage=Results`; F1146). Both gate scripts hold a SystemRequired execution state
while they run, since automatic idle sleep froze two night runs for 2.6 h (F1146). Timeouts allow 20 ticks/s plus 150 s, since a 500-body pile-up runs at about 21.
`summary.md` is rewritten after each run; the logs of passing runs are trimmed. nightly-repro-1
(19 min) reproduced the F514 manifold pause from `lemans-angular-13445` at tick 27782; F512
had removed the angular pauses, and the other two repros ran into 514-body pile-ups.

**Proof that the memory check catches F482.** A build with the F482 leak put back (opponent
engines on `PlaybackSettings::LOOP`; `local/build-gate/leak-f482/`) grew 4.68 MB/s on
`memory-race.ini` (2,841 to 3,597 MB in 5 min) and failed; the clean build in full-3 fitted
-0.11 MB/s over 480 s.

**Why CPU time for perf.** The tick fans out over every core (`grid_tools::parallel`), and the
gate shares the PC with other sessions' builds. Two multi-threaded runs of the same 3000 ticks
on 20 October 2026 gave Milan 14.4 and 9.3 ms per tick, Spa 3.2 and 1.4 ms, Long Beach 1.2 and
1.5 ms: no budget can separate a regression from that. `grid-soak perf` therefore runs each case
with `GRID_THREADS=1` (bit-identical results, `parallel.rs`) and sums the process CPU time
(`GetProcessTimes`) inside each `Session::step`. CPU time alone was still not stable:
- the i7-12700 is hybrid, and logical processors 16–19 (E-cores) spend twice the CPU time of a
  P-core on the same tick (Haruna seed 30, pinned to one processor: 0.30 and 0.31 ms on 2 and 3,
  0.62 and 0.66 ms on 17 and 19), so the gate pins perf with `--affinity FFFF`;
- even pinned, a pass with 8 compiler/grid processes running gave Spa 11.7 ms instead of 1.6–1.9
  and Milan 23.8 instead of 8.9–10.5 (likely kernel time from page faults on this memory-bound
  PC; not proven). Such noise does not repeat, a regression does: a case over budget runs again
  up to `--retries` (2) times and keeps its best.

The budget (`tools/build_gate/perf_budget.tsv`) is the best of two pinned passes on 20 October
2026 on F519 (perf-7); Milan seed 41 (11.4 ms CPU per tick, 111 prop bodies) and San Francisco
seed 49 (8.5 ms, 122 bodies) are the heavy cases, the others 0.4–3.1 ms. A row also stores the
scenario digest and peak body count. The next pass (perf-8) ran beside another session's cargo
build that started during it: 6 of 13 tracks came out 7–50% over even after the retries. So
the gate waits up to `-PerfWaitMinutes` (15) for running compilers (rustc, cargo, link,
rust-lld, clippy-driver) before perf, and names any still running in the reason of a case over
budget (a compiler that starts and ends inside the perf phase is not seen). Re-record the budget with
`tools\build_gate.ps1 -RecordBudget` (written to the run folder; copy it over
`tools/build_gate/perf_budget.tsv`) after an intended cost change.

**Expected failures.** `tools/build_gate/expected.tsv` (run regex, check, reason regex,
reference) turns a known problem into `xfail`; an entry not seen in a run is listed as
`gate_expected_not_seen` (fixed, or intermittent). Slowness reasons carry the run's peak prop
body count ("prop bodies up to N"), so the known cost of broken props is matched only where a
pile-up happened, and a slow race without one still fails.

### Test runner: cargo-nextest (F994 item 6, F1090)

**Adopted for the gate's target-selected test runs, 2 December 2026.** cargo-nextest 0.9.152
(official GitHub release `cargo-nextest-0.9.152-x86_64-pc-windows-msvc`, SHA-256
`233efae1…92d9d7`, checked at download) is installed as `%USERPROFILE%\.cargo\bin\cargo-nextest.exe`;
the downloaded copy stays in the main checkout's `local\tools\cargo-nextest-0.9.152\`.

A/B on 2026-12-02 01:00–01:37, the workspace suite of the full gate, one build-lock + gpu-lock hold
(`-Exclusive`), no other compile running, the same release build for both (scratchpad script
`nextest_ab_inner.ps1`; logs in the fervent-edison worktree's `local\nextest-ab\`):

| Run | Command | Wall time | Result |
|---|---|---|---|
| build | `cargo test --workspace --release --lib --test * --bin grid-app --no-fail-fast --no-run` | 527.1 s | exit 0 |
| A | the same `cargo test ... -- --include-ignored` | 187.5 s | 23 result lines, 1976 passed, 0 failed |
| B | `cargo nextest run --workspace --release --lib --test * --bin grid-app --no-fail-fast --run-ignored all` | 103.6 s (nextest: 101.6 s) | 1974 tests across 21 binaries, 1974 passed, 0 skipped, 1 leaky |

- **Same tests.** A's two extra "passed" are the `gpu_test_process` child runs (two result lines
  "1 passed; 1 filtered out"): libtest prints a line for each child, nextest counts the parent test
  only. Both runs had 21 test binaries with the same tests; nothing was skipped or filtered.
- **Equally strict.** A target selection (`--lib`, `--bins`, `--bin`, `--test`) runs no doctests in
  either runner, so the gate's selector commands lose nothing. `--run-ignored all` is
  `--include-ignored`; `--no-fail-fast` keeps going after a failure; nextest exits 100 when a test
  fails, so the step fails. Nextest retries no test except the GPU-device tests below (two retries,
  named in the step status), so any other flaky test still fails the gate.
- **Faster:** 45 % less wall time for the test run (187.5 s → 103.6 s). libtest runs the 21 binaries
  one after another and the grid-app binary (1108 tests, 95 s) and grid-tools (427 tests, 70 s) one
  after the other; nextest runs every test as its own process, all binaries together.
- **Leaky:** `transition::tests::a_hand_off_passes_on_the_marker_the_leaving_screen_waits_for`
  passed but left a handle open after it ended (nextest's "leaky"). That is a pass, not a failure.
- **Limits.** One A/B run, A before B (both after the same build, so neither had a cold disk cache).
  Peak memory with one process per test was not measured; on this memory-bound PC watch the first
  full gates. Per-test processes also mean a test can no longer depend on another test's state in
  the same process; none did in the A/B.

How prepush uses it (`tools/prepush.ps1` header "Test runner"):

- The compile steps stay `cargo test ... --no-run` under the build lock; nextest reuses their
  output (it printed "Finished ... in 0.70s", nothing recompiled).
- A run step whose command names its targets and ends in `-- --include-ignored` becomes
  `cargo nextest run <same selection> --run-ignored all`: test-workspace, test-grid-formats,
  test-grid-tools, test-grid-tools-bins, test-grid-world, and since the GPU follow-up below also
  test-grid-app (`--lib --bins --test *`). Its lib is a cdylib, which has no doctests, so the set
  of tests is the same as plain `cargo test -p grid-app`; the old note that it ran grid_android's
  doctests was wrong (its log has no Doc-tests section).
- The step status reads nextest's `Summary [...] N tests run: N passed` line (`(N passed,
  M failed, nextest)`); the pass cache keys on the converted command, so the first gate after the
  switch reruns a step once.
- `slow-timeout` in the default profile (60 s, 10 periods): a test that hangs is stopped after
  10 minutes and named in the step status (`[N stopped at the per-test limit: ...]`), and the
  other tests finish (F1669). Before that one hung test cost a
  gate its whole 45-minute step limit.
- The deadline report (`Get-BuildLockHangReport` in build_lock.ps1) also quotes nextest's
  `SLOW [> 60.000s]` lines, which name a hung test as libtest's "has been running for over 60
  seconds" lines do.
- Fallback: without cargo-nextest (another PC, a fresh profile) the gate runs `cargo test` as
  before; `GRID_TEST_RUNNER=cargo` forces it (for a comparison or if nextest misbehaves).

GPU-device tests run alone, with a bounded retry (`.config/nextest.toml`, F1090 follow-up,
2 December 2026). After the switch, `grid-app::bin_buffer_upload bin_buffers_follow_scene_changes`
aborted with 0xc0000005 in nearly every full gate (three of career13's, three of fervent-edison's
on 2 December). WER event 1000 names the NVIDIA D3D12 user-mode driver `nvwgf2umx.dll`
32.0.16.2101 at +0x804076/+0x8040b2, the same fault F922 moved out of the grid-app unit-test
process. The test builds eight Bevy apps in one process: one stays alive, and seven fresh ones each
open and drop a device. Beside the parallel suite, each device creation took 22–76 s instead of
under 1 s, and the abort came after 165–281 s, when every other GPU test had long finished. The
same signature also hit the test alone under the gpu lock (spatial-audio, 2 of 3 that evening) and
on 2026-12-01 before nextest (F1055). So the cause is driver/GPU state plus load, not parallelism
alone. The config:

- the `gpu` test group (`max-threads = 1`) with `threads-required = "num-test-threads"`: every test
  that opens a device (the seven grid-app integration test files and the in-binary
  `in_own_process` tests) runs alone, as under `cargo test`;
- `retries = 2` for those tests only. A test that passes only on a retry is FLAKY in nextest's
  summary, and prepush appends `[N flaky, passed on a retry: ...]` to the step status, so a retry
  shows in the gate verdict and the log entry quoting it. A third failure fails the gate. No other
  test is retried.
- `gpu_test_process::tests::device_tests_run_alone_under_nextest` fails when a unit test calling
  `in_own_process`, or an integration test file that opens a device, is not covered by the
  override, or when a retry setting appears anywhere else.

Measurements on 2026-12-02 evening: one gpu-lock hold, the gate's workspace nextest command, the
same release build. Other sessions' builds ran meanwhile. The logs and the script
(`local/gpu-group/measure.ps1`, which samples available memory, commit and CPU every 2 s) are in
the fervent-edison worktree.

| Run | Setting | Result |
|---|---|---|
| base-full | no config, whole suite in parallel | bin_buffer_upload ABORT after 306.5 s; min available 5.2 GiB, peak commit 66.8 GB |
| base-load | no config; the suite without the GPU tests, with bin_buffer_upload looped beside it (no other GPU test running) | 1st run ABORT after 228 s, then 2 passes (14 s, 16 s) |
| base-gpuonly ×2 | no config; the 8 grid-app integration tests in parallel, nothing else | 2/2 pass, 13.5 s / 14.1 s |
| fixed-full ×3 | `.config/nextest.toml` | 3/3 pass (2040 tests), no retry used; bin_buffer_upload alone in 12.4 s / 12.1 s / 65.2 s; suite 289–430 s; min available 7.2 / 6.4 / 0.4 GiB |

Concurrent device creation by itself did not fault: the GPU tests in parallel passed. Load
beside the test did: the fault came with no other GPU test running. Memory exhaustion is not
the trigger either. base-full faulted with 5.2 GiB available, while fixed-full-3 passed with
0.4 GiB at its low point. Nextest's peak memory, measured this time (F1090 left it open): machine
commit 60–68 GB during a suite run, with other sessions' builds included. The first full gate
with the config (F1090 follow-up's log entry) passed with one reported retry: bin_buffer_upload
aborted after 34 s while it ran alone, then passed in 15.9 s. Running alone lowers the fault
rate but does not remove it, so the retry is needed. The crate tier's test-grid-app still ran
plain `cargo test` then, and bin_buffer_upload aborted there (alone, no retry) in the push's
precheck (`local/prepush/20261202-233041`); test-grid-app now runs through nextest too. The base runs also failed the new scanner test,
because no config was there; that is the guard working.

Root cause (2026-12-03, log entry "bin_buffer_upload driver crash"): the fault needs a process
that creates a new wgpu device after earlier ones were dropped. Under CPU load every crashed run
had already made 4 to 7 devices, never 1, and `WGPU_BACKEND=vulkan` crashed just as often,
because the NVIDIA Vulkan driver runs through the same nvwgf2umx code. bin_buffer_upload was the
only test that made a device per app; since F1130 its apps share the live scene's device
(`RenderCreation::Manual`, as `front_end_host.rs` does): 0/48 crashes under the same load
that crashed the old binary in 11 of 32 runs. A new device test that builds several
apps should do the same. The gpu group and the bounded retry stay as a safety net.

## Build and test cost — 16 October 2026

Owner request: parallel sessions build slowly and load the CPU. Findings and changes:

- **Tests are cheap; builds are not.** In a full release run with `--include-ignored` (local/visual-damage/tests-f306.log), all test bodies take about 85 s together; 63 s of that is the grid-tools asset tests. 161 of the 170 test executables are empty: they are the unit-test harnesses of the grid-tools probe binaries, and none of them has a `#[test]`. Plain `cargo test --workspace` still compiles and links every one.
- **Alias.** Repository `.cargo/config.toml` defines `cargo t`, which is `test --workspace --release --lib --test * --bin grid-app`. Add `-- --include-ignored` for the asset tests. It runs every real test: library unit tests, `grid-formats/tests`, and the grid-app binary tests. It skips the empty probe harnesses. The flag set was checked on a throwaway workspace: a library, an integration test and an app binary ran; the probe binaries were not built as tests. `cargo td -p CRATE` is the per-package variant for quick iteration, `test --release --tests`: every target with a test harness of that package (library, binaries, integration tests). Until F800 it was `test --lib --test *`, which fails for grid-app ("no test target matches pattern `*`": its tests are in the binary). Until L06 of the 2026-12-02 leftover audit it used the dev profile; that rebuilt all of Bevy in debug per worktree (the seed holds only release artifacts) and left 5 to 13 GiB of `debug/` in each build dir that used it (docs/DISK_USAGE.md section 13). Plain `cargo test`, `check` or `clippy` without `--release` do the same; use the release profile everywhere.
- **Alias in worktrees (17 October 2026, P9).** A worktree under `C:\Dev\Reassembly\.claude\worktrees\` also reads the main checkout's `.cargo/config.toml`, and cargo merges the two `t` alias arrays. `cargo t` then fails at once: "the argument '--workspace' cannot be used multiple times". In a worktree, spell it out: `cargo test --workspace --release --lib --test "*" --bin grid-app --no-fail-fast -- --include-ignored`. `cargo td` fails the same way ("the argument '--lib' cannot be used multiple times"). Since F800, `tools/build_lock.ps1 cargo t|td ...` expands the array alias from its own checkout's `.cargo/config.toml` before it calls cargo (`Expand-CargoAlias`), so both aliases work through the lock in every worktree. A string alias would not help: a string in one file and an array in the other stop cargo from loading its configuration at all, and the main checkout keeps the array form until a release merges.
- **sccache v0.18.0, measured and not adopted.**
  - Source: official GitHub release `sccache-v0.18.0-x86_64-pc-windows-msvc.zip`, SHA-256 `8965c74d…348363d`, matching the published `.sha256`. A first download through Invoke-WebRequest was truncated (5.9 of 9.7 MB) and failed the check. curl gave the full file.
  - Unpacked at `C:\Users\debros\Tools\sccache-dl-v0.18.0\x\…\sccache.exe`. It is not enabled.
  - `cargo build --release -p grid-formats` (3 crates):
    - same build dir after `cargo clean`: 3/3 hits, 22.9 s → 3.7 s;
    - a different build dir: 0 hits, 17.7 s / 16.3 s. `SCCACHE_BASEDIRS=C:\cargo-build` did not help.
  - Because every worktree has its own `C:/cargo-build/{workspace-path-hash}` build dir (F328), sccache cannot share dependency builds between sessions. Cargo already covers rebuilds within one directory.
  - A single shared build dir would serialise parallel sessions on cargo's lock, so it is not used.
- **Priority.** While many sessions build at once, the coordinator can keep `cargo`/`rustc`/`link` and test processes at BelowNormal priority (a temporary background loop, no system setting), so the desktop stays responsive. **Pitfall (19 October 2026):** career's release build of grid_app hung twice for about 100 min, its rustc using 26–74 CPU-seconds, both times when launched from a PowerShell script (`Start-Process -NoNewWindow`, redirected output) with BelowNormal set on cargo and inherited by rustc. The same build from Bash at Normal priority finished. Also that day, career's cargo (pid 48544) sat at 0 CPU-seconds for 11 min with `~/.cargo/.package-cache` open while two other cargos queued on it ("Build speed", package-cache lock). Cause not proven (starvation at BelowNormal or that launch path). Do not lower the priority of cargo/rustc while other sessions compile.
- **Build-dir seeding, adopted.** Cargo's fingerprints for registry dependencies depend on neither the build dir nor the workspace path. So a copy of another checkout's build dir makes them Fresh, and only our workspace crates rebuild.
  - Measured on a throwaway workspace: 1 s instead of 32 s.
  - Measured on this repository: release `cargo build -p grid-app` in a fresh worktree, with 6 other sessions building:
    - unseeded: 1607 s, 345 crates compiled;
    - seeded: 107 s, 4 compiled (grid-formats/world/tools/app), 341 Fresh. The robocopy seed took 2 s for 2.3 GB.
  - `tools/seed_build_dir.ps1` does this. It skips `incremental`, keeps timestamps, and does nothing if the build dir is non-empty. The default source is `C:\cargo-build\seed`, a release build of main 6301772 kept by the coordinator.
  - The seed has only the release profile, so dev/check/Clippy artifacts still build once per worktree. If a dependency changes, the stale seed is harmless: that crate simply rebuilds. (19 October 2026: the seed now also holds the release tests, the release Clippy and Android; see "Build speed" below.)
- **Probes moved (17 October 2026, F352).** See "Research probes crate" below.

### Build speed — 19 October 2026

Owner: "Builds are taking a long time. Can we cache some of the work and rebuild only what is needed?" (translated). Each change below was measured before and after and kept only if faster with unchanged results. Tools: `tools/time_build.ps1` (wall clock plus, sampled every 2 s, the number of other rustc/link processes ("load"), CPU % and the lowest free RAM); raw records in this worktree's `local/build-speed/times.jsonl` (zealous-solomon-d3c368, moved to the main checkout's `local/worktree-evidence/` on archive). cargo/rustc 1.99.0, MSVC link.exe 14.44.35207, rust-lld from the 1.99.0 toolchain.

**The PC is memory-bound, not CPU-bound.** During every measurement the commit charge was 56–59 of 65 GB and free RAM 0.1–1 GiB (destiny2 8.8 GB private, firefox 9.6 GB, Claude 6.3 GB, ChatGPT 3 GB, rustc 6 GB). CPU averaged 22–49 %. The same `touch main.rs; cargo build --release -p grid-app` took 282, 665, 1073 and 553 s in a row. Sampling the grid-app rustc showed about 1.1 busy cores even at `-j 12` (19 threads), and 0.2 cores while free RAM was lowest. Numbers below are therefore paired with their load; only large differences count.

| # | Change | Before | After | Decision |
|---|---|---|---|---|
| 1 | Android artifacts in the seed (both APK variants and `cargo ndk` Clippy); `build_android.ps1` adds them to its build dir (`seed_build_dir.ps1 -Android`) | APK build in a build dir with the desktop seed but no Android artifacts: normal 2515 s, `-Profile` 3836 s (steps of the seed build, other sessions building); the coordinator saw 857 s for one profile APK on b098463 | a fresh build dir seeded from the new seed (desktop copy 4 s, `-Android` top-up 8 s): normal APK 288 s (only our four crates compiled), `-Profile` 207 s (grid-app only), `-Clippy` 26 s, normal APK again after Clippy 230 s (grid-app only; no Bevy rebuild). Load 0–3, free RAM 2.3–6.7 GiB (firefox 9.5, destiny2 9.3, Claude 7.2 GB) | adopted |
| 2 | Release test and release Clippy artifacts in the seed (`tools/build_seed.ps1` builds exactly the pre-push commands) | first `cargo clippy --release --workspace --all-targets` in a seeded worktree: 1260 s, 283 crates checked (load 5, free RAM 0.8 GiB); in the seed build itself 739 s. First `cargo test … --no-run`: 808 s (load 8, 0.7 GiB) | the same worktree reseeded from the new seed (our four crates compile each time, by design): `cargo build --release` 323 s (was 599 s on the old seed), tests `--no-run` 257 s, first Clippy 39 s (4 crates checked). Load 1, free RAM 8–10 GiB, firefox 9.3 / destiny2 9.3 / Claude 7.4 GB; the "before" runs had load 5–8 and 0.4–0.8 GiB free, so part of the gain is the quieter PC, but Clippy no longer checks 283 dependencies | adopted |
| 3 | rust-lld for x86_64-pc-windows-msvc (repository `.cargo/config.toml`) | grid-app.exe link, the same objects: link.exe 27.0 / 23.0 / 25.1 s; grid-opponent-race: 1.14 / 0.92 / 1.05 s | rust-lld 2.5 / 2.6 / 2.3 s; 0.71 / 0.62 / 1.00 s | adopted |
| 4 | Higher `jobs` or a machine-wide jobserver | `touch main.rs; cargo build --release -p grid-app -j 4`: 282 s, 1073 s | `-j 12`: 665 s, 553 s | rejected; `jobs = 4` unchanged |
| 5 | `grid-soak quick` default jobs: a third of the hardware threads, 2..6 (6 here) | `--jobs 2`: 1279 s (load 6, free RAM 6.4 GiB) | `--jobs 6`: 417 s (load 4, 6.5 GiB); the same 24 per-seed digests, statuses, ticks and losses | adopted |
| 6 | `incremental = true` for release | — | — | not measured |

**1–2. One seed for every command a session runs.** `tools/build_seed.ps1 -Checkout <clean checkout of main> [-Swap]` builds into `C:\cargo-build\seed-next` (through `CARGO_BUILD_BUILD_DIR`, so the live seed stays valid) and only then swaps it in. Steps: `cargo build --release`; `cargo test --workspace --release --lib --test * --bin grid-app --no-run`; `cargo clippy --release --workspace --all-targets -- -D warnings`; `build_android.ps1` and `build_android.ps1 -Profile` (the `profile` feature enables bevy/trace and bevy/debug, so Bevy gets other hashes); `cargo ndk … clippy --release --lib -p grid-app`. `seed.json` records the revision, rustc and each step's time. Measured steps of the first lld seed (from f89efd2, the same load as above): release from nothing 71 min 57 s, tests 17 min 51 s, Clippy 12 min 19 s, normal APK 41 min 55 s, `-Profile` APK 63 min 56 s, `cargo ndk` Clippy 3 min 31 s; 5.43 GiB (desktop part 2.8, Android 2.7). That Clippy ran without JAVA_HOME and spoiled the APK artifacts (below), so the Android part was redone with `-AndroidOnly` from 7e50a53 in one environment: APK 31 min 36 s, `-Profile` 13 min 12 s, `-Clippy` 3 min 19 s. Rebuilding the whole seed after a Cargo.lock change therefore takes about 2–2.5 h on this PC under the usual load; run it when few sessions build.
- `seed_build_dir.ps1` copies the desktop part (default) or adds only the files a build dir lacks (`-Android`, never overwriting one). Android artifacts are not copied by default (2.7 GiB): `tools/build_android.ps1` adds them before each `cargo ndk` build (`-NoSeed` skips that).
- **Our own crates are never seeded.** Cargo hashes workspace crates relative to the workspace root, so `grid-app-<hash>` is the same unit in every worktree, and its freshness is then decided by file times alone. Observed: a worktree with an uncommitted grid-soak change, reseeded from a seed built after that edit, finished `cargo build --release` with nothing compiled, keeping the seed's code. `build_seed.ps1` deletes the fingerprints and outputs of grid-formats/world/tools/app/probes, and `seed_build_dir.ps1` excludes their `.fingerprint`/`build` dirs when copying (this also covers older seeds). The registry crate `grid` stays. After the fix the same reseed compiled exactly grid-formats, grid-world, grid-tools and grid-app.
- **Patched crates in `third_party` get fixed file times** (F1650). They are path crates, and cargo judges path crates by file times, so a new checkout made naga, wgpu-core, wgpu-hal, bevy_render, bevy_pbr and bevy_core_pipeline stale even when their content was the seed's; wgpu and all of Bevy's render crates followed (22 crates; two push gates of 22 December hit their 40-minute build limit this way). `tools/vendor_times.ps1` compares each crate's git tree with the seed's revision. `build_seed.ps1` and `seed_build_dir.ps1` give identical crates the same fixed time (1 January 2020), so they stay Fresh; an edit or a git checkout sets a new time and the crate rebuilds. Crates that differ from the seed are not copied: before, a checkout older than the seed silently kept the seed's code for them. Test: `py -I tools/tests/test_seed_build_dir.py`. Refresh the seed when `third_party` changes, otherwise the changed crates and everything above them build once per worktree.
- `build_seed.ps1 -Reuse` starts from a copy of the live seed, so only what changed compiles. `-Out` refuses content of another revision, because fixed times would hide the difference from cargo. With `-NoAndroid` it is an ordinary build (21 min on 22 December 2026; run it through `build_lock.ps1 -HoldMinutes 100`) and keeps the old Android artifacts. A new worktree then compiled only our four crates: 452 s (F1653).
- **One JAVA_HOME for every Android build.** jni-sys 0.3.1's build script declares `rerun-if-env-changed=JAVA_HOME`. When it reruns, its output is newer than every Android crate built before, and cargo rebuilds all of them (jni → ndk-sys → android-activity → winit → all of Bevy's render crates: 44 units, 48 min here) even if JAVA_HOME returns to its old value. The first lld seed's last step, a bare `cargo ndk … clippy` without JAVA_HOME, spoiled its APK artifacts that way (`cargo -v`: "Dirty jni-sys v0.3.1: info of dependency `jni-sys` changed"). Hence `build_android.ps1 -Clippy`: run the Android Clippy through the script, which sets the pinned JDK, never as a bare `cargo ndk` from a shell with another or no JAVA_HOME.
- `seed_build_dir.ps1 -Reseed` replaces a build dir with a fresh seed copy (refuses while a cargo holds its `.cargo-build-lock`): 6.5 s instead of rebuilding every dependency after the linker switch.

**3. rust-lld.** `cargo rustc … -- -C save-temps --print link-args` kept the objects and printed the exact link line; `link.exe` 14.44.35207 and `rust-lld -flavor link` then linked the same inputs (vcvars64 environment), three times each.
- Checks: both grid-opponent-race executables give exactly the F448 identities (solo 6bc60af8…2cd6, 12-car 8f932cff…181f, 12-car with DF01 and characteristics d5eec9ba…1103). `tools/sample_profile.py` symbolizes both PDBs alike (the same functions and shares), and with a `debuginfo=limited` build `--lines-in main` gives the same source lines for both linkers. A rust-lld build of F454 (5004cf9 + this change) gives the canonical F454 identities of the "Identity check" procedure: solo 7b01ee41…81cd, 12-car e70bc44c…0e59.
- Cost: **cargo treats a linker change as a change of every unit** ("the config settings changed", seen on a throwaway serde workspace), so each build dir rebuilds all dependencies once. Hence the seed is built with rust-lld, and existing worktrees run `seed_build_dir.ps1 -Reseed` once.
- The linker key is scalar, so the P9 alias merging does not apply: a worktree's own `.cargo/config.toml` wins over the main checkout's.

**4. Jobs.** Rejected; `~/.cargo/config.toml` is unchanged (`jobs = 4`).
- The extra threads are not used: a seeded build compiles a serial chain (grid-formats → grid-world → grid-tools → grid-app), and the grid-app rustc used about 1.1 cores with 12 tokens (LLVM workers waiting on the single-threaded front end and IR generation).
- On this memory-bound PC more parallel LLVM work only adds RAM: the `-j 12` runs dipped to 0.1 GiB free.
- A shared GNU-make jobserver also needs `CARGO_MAKEFLAGS` in every cargo's environment, which running Claude/Codex sessions do not get, and a killed cargo leaks semaphore tokens for good.

**5. Quick soak.** Each scenario is its own process (150–320 MB peak, seeds 1 and 3), so parallelism cannot change a result; the 24 digests, statuses, ticks and losses were compared seed by seed. `--jobs N` still overrides; long runs keep 2. F445's Nürburgring set-up cost (`scene::read_renderable_draws`) was in grid-app's prop drawing; grid-soak (grid-tools) never calls it.

**6. Incremental release builds** were not measured. Unlike 1–5 they change the generated code of every release executable, including the prototype, so they would need their own performance and identity validation.

**Other observations.**
- **Package-cache lock.** Several cargo runs waited minutes on "Blocking waiting for file lock on package cache" (the seed build three times; a release build in this worktree 9 min; also G133). That lock is `~/.cargo/.package-cache`, taken exclusively during resolution and downloads by every cargo on the PC. On 19.10 09:44–09:55 a career-session cargo sat at 0 s CPU with that file open while two more queued, then went on. The holder was not identified. Restart Manager queries (which processes have the file open) every 2 s from 09:52 showed only that cargo and the two waiters; a non-blocking lock probe at 09:56 found the file free. `local/build-speed/package-cache-holders.log` keeps the record. Over 5 h of that logging every hold lasted 3 s or less except two, both by career's PowerShell-launched offline grid-app build (the BelowNormal launch path of the "Priority" pitfall above): 09:52–09:57 with two cargos queued behind it, and 42 s at 11:32. Likely a priority inversion: a starved low-priority cargo holding the machine-wide lock stops every other session's cargo at its start. Not proven; one more reason not to lower cargo's priority.
- **Soak page faults.** Two running quick-soak scenarios caused about 180 000 page faults/s, nearly all demand-zero, and the System process used 34 % CPU zeroing pages. That points at per-tick allocations large enough to go back to the OS. Not investigated here (engine code).

## Tests that open a GPU device (F922)

A unit test that opens a real GPU device (`request_device`, `enumerate_adapters`, `request_adapter`,
`RenderPlugin`, `DefaultPlugins`, `RenderCreation`) runs its device work through
`crate::gpu_test_process::in_own_process(body)`. The helper re-runs the same test binary filtered to that
one test (`--exact`, one thread) and checks that the child passed exactly one test. The parent never loads
the driver, and the libtest process keeps running the CPU tests in parallel. The unit test
`gpu_test_process::tests::device_tests_run_in_their_own_process` scans every `#[cfg(test)]` module in
`crates/*/src` and fails on device code outside the helper. Integration tests in `crates/*/tests/` are
processes of their own, so they need nothing; `bind_dedupe` already renders in child runs.

Why: with NVIDIA driver 32.0.16.2101, the D3D12 user-mode driver's own worker threads (thread entry
`nvwgf2umx.dll+0xfd2d56`) read freed memory at `+0x8040b2` minutes after the one test that opened and
dropped a D3D12 device had passed. The whole grid-app test process then died with 0xc0000005, during
unrelated CPU race tests (G433, F906). The whole binary crashed in 2 of 21 parallel runs; 10 runs of
only the GPU test and the race tests never did. `RUST_TEST_THREADS=1` only hid it.

Diagnosis tools: grid-app Windows test builds include `test_crash_report` (a vectored exception
handler installed before `main`). On an access violation it writes the faulting module and offset,
thread name and stack to stderr. `tools/test_crash_repro.ps1` runs a test binary N times under the
build lock and reports passes, crashes, the event-1000 module, and whether `-WatchModule` was ever
loaded in the test process.

## Research probes crate — 17 October 2026 (F352)

The 158 one-off research probes moved with `git mv` from `crates/grid-tools/src/bin` to the new workspace crate `crates/grid-probes`. Their names, sources and outputs are unchanged, and they still build to `target/<profile>/<name>.exe`, so the `tools/validate_*.py` scripts that run those executables are unaffected.

- **Kept in grid-tools** (working tools): `grid-tools` itself, `grid-soak`, `grid-opponent-race` and `grid-private-parameters` (`tools/update_prototype.ps1`).
- **Not a default member.** `cargo build` and `cargo test` at the root skip the probes. Anything with `--workspace` (`cargo t`, the pre-push Clippy) still includes them.
- **Building a probe:** `cargo build --release -p grid-probes [--bin NAME]`. `cargo build --bin NAME` from the root also works. The `hw-sse` feature is forwarded.
- **No test harnesses.** Every probe has a `[[bin]] test = false` entry, since none has a test. A new probe works without an entry, and gets a harness until one is added.
- **References updated:**
  - `tools/*.py` that hash a probe's source now name `crates/grid-probes/src/bin/…`. Their recorded identity keys change on the next run.
  - docs reproduction commands now say `-p grid-probes`.
  - PROJECT_LOG history is left as written.

Measured on this PC: wall clock, release, right after `touch crates/grid-tools/src/lib.rs`, with other sessions building at the same time. "load" is the number of rustc/cargo/link processes running at the start. Logs and tables are in the main checkout's `local/grid-probes/`.

| command | before | after |
|---|---|---|
| `cargo build --release` (root) | 101.4 s (load 3) | 56.7 s (load 2) |
| `cargo test --workspace --release --no-run` | 47.8 s, 173 test executables (load 3) | 29.7 s, 15 (load 0) |
| `cargo t --no-run` (alias flags) | 27.2 s, 11 (load 3) | 33.1 s, 11 (load 3) |
| `cargo clippy --workspace --all-targets --release -D warnings` | 14.9 s (load 0) | 18.9 s (load 3) |
| `cargo build --release -p grid-tools` | 35.9 s (load 0) | 12.5 s (load 4) |
| `cargo build --release -p grid-probes` | (part of the rows above) | 38.1 s (load 0) |

Reading:
- Ordinary builds that used to relink all 161 binaries roughly halve (grid-tools alone: about a third).
- A plain workspace test build no longer compiles 158 empty harnesses.
- `cargo t` and Clippy cover the same targets as before. Their differences are within the noise of concurrent builds.

## Sampling profiler — 15 October 2026

The session is not elevated, so samply, WPR/xperf and other ETW profilers cannot sample, and none of them besides the inbox `wpr.exe` is installed. Nothing was downloaded. Added the independently authored `tools/sample_profile.py`, run with the bundled Python 3.12.14 `-I`. It uses only `ctypes` and the Windows 11 system `dbghelp.dll`:
- it suspends each target thread about every millisecond and walks the stack with `StackWalkEx`, including inline frames;
- it symbolizes with `SymFromInlineContextW` / `SymGetLineFromInlineContextW` against the PDB of a `CARGO_PROFILE_RELEASE_DEBUG=limited` release build;
- it reports self/inclusive shares, call paths and `--lines-in FUNCTION` per-line shares.

Proved by profiling the 12-car `grid-opponent-race` (about 250 samples/s on the race thread). The resulting optimizations and their verification are in [TICK_PERFORMANCE](TICK_PERFORMANCE.md). Known artifact: the statically linked CRT `memcpy`/`memset` shows as `_NLG_Return2`.

## Video analysis decoder — 9 October 2026

After checking PATH, existing research tools, bundled runtimes and Python modules, no FFmpeg/ffprobe, PyAV or OpenCV decoder was found in those locations. Installed official PyAV **19.0.0** Windows wheel `av-19.0.0-cp312-abi3-win_amd64.whl` only into ignored `local/tools/video-python`, with bundled Python **3.12.14** and no global interpreter change. SHA-256 **96e4c0981ec21cadfef4c0b840d04a5e3c3be821894aa6a7d7a8ee870ba6b727** matches [official PyPI metadata](https://pypi.org/pypi/av/19.0.0/json). Wheel/source record: `local/tools/video-decoder/source.json`. Proved useful operation by decoding all18,021AV1frames and AAC audio in the owner's actual GRID recording and exporting170timestamped samples. [Analysis, versions, evidence and limits](DONINGTON_RACE_VIDEO_2026-10-09.md). This validates local video analysis, not recording-time capture-hook behavior or Rust game compatibility.

## Gameplay recorder inventory — 9 October 2026

Bounded PATH/default-location/uninstall/research-directory checks found no OBS installation; this is not a full-drive search. Read-only system inventory identifies Xbox Game Bar `7.326.10010.0`, NVIDIA App `11.0.9.251`, NVIDIA RTX4070 driver `32.0.16.1692` and Intel UHD770 driver `32.0.101.7088`. Initial sandbox Appx/CIM queries denied access; escalated inventory succeeded. Existing portable AHK remains `2.0.29`. No new tools installed or actual gameplay recording tested. [Owner recording guide](GAMEPLAY_RECORDING_GUIDE.md) starts with Game Bar and offers OBS as an optional consistent recorder; official OBS download listed `32.2.2` on inspection. Inventory evidence: `local/recordings/recorder-inventory-20261009.json`. These are inventory/recommendation claims, not validated GRID recording compatibility.

Updated: 6 October 2026 (Europe/Kiev).

## Initial inventory

See [Phase 0 report](PHASE0.md#tools-checked-before-additions) for search scope and limitations. Absence means not found in inspected locations, not an exhaustive scan of every drive.

| Component | Version / location | Validation |
|---|---|---|
| Python | Codex bundled 3.12.14 | PE inventory, dump parsing and scripts run successfully |
| Git | Codex bundled 2.53.0.windows.3 | `git --version` |
| Node | Codex bundled 24.19.0 | `node --version`; npm absent from PATH |
| Existing JDK | OpenLogic 21.0.9, 64-bit; `C:\Program Files (x86)\Steam\steamapps\common\Songs of Syx Demo\jre` | Both java and javac report 21.0.9; Ghidra compatibility pending |
| ProcDump | 12.01; `local/tools/procdump` | Mini/full dumps captured actual GRID startup exception |
| Capstone | 5.0.6; `local/tools/python` | Runtime x86 instruction and caller disassembly |

ProcDump official source, Microsoft signature and ZIP hash are recorded in `local/tools/procdump-source.json`. Capstone was installed only with `--target local/tools/python`, not into the bundled interpreter's environment.

## Phase 1 additions and validation

| Tool | Pinned release and location | Proven operation |
|---|---|---|
| Ghidra | 12.1.4, `C:\Users\debros\Tools\grid-research\ghidra_12.1.4_PUBLIC` | Imports the captured runtime image as x86 and decompiles four known functions |
| x64dbg / x32dbg | Release 2026.05.27, `local/tools/x64dbg/release`; x86 `headless.exe` used | Attaches to GRID and reads the first/last-chance access violation; early call-site breakpoint remains unproven |
| Process Monitor | Microsoft 4.11, `local/tools/procmon` | Captures startup and exports actual GRID resource/configuration operations |

Downloads came from the official projects. Ghidra ZIP SHA-256 `ddac49f903da9d5bac833e5cc79395098b9c33cfd3279be5f31bd00387d2d4db` and x64dbg ZIP SHA-256 `d41966dfc5b435a372798245300ca0ab7bb8e48bdbf48512c6fb20fcca427697` match their GitHub release asset digests. Procmon ZIP SHA-256 `80a6442b46af762ed1432f6fec3f7e20366bed62a2522b3486503398a40a1128`; all extracted executables have Valid Microsoft Corporation Authenticode signatures. Exact source URLs and verification results are in `local/tools/*-source.json`.

### Ghidra

The pinned 12.1.4 release requires Java 21 and accepts Python 3.9–3.14. It successfully uses the existing game-bundled JDK 21.0.9. The development branch's Java 25 requirement does not apply to this release. Requirements were read from the [pinned release documentation](https://github.com/NationalSecurityAgency/ghidra/blob/Ghidra_12.1.4_build/GhidraDocs/GettingStarted.md), saved at `local/phase1/ghidra-release-requirements.md`.

First installation under the Cyrillic workspace path caused Log4j JAR-URL XML parsing errors. Decompilation still completed, but normal application logging did not. The installation was moved, without replacement or deletion of original game files, to the ASCII user Tools path above. Reopening the same project then produced normal logs and four `GRID_PROBE_OK` results. No duplicate JDK was installed.

`tools/export_runtime_image.py` exports a private **memory-layout snapshot**, not a playable/patched executable. Image size 15,925,248 bytes; captured bytes 15,917,056. An uncaptured 8,192-byte range at RVA `0xed8000` is zero-filled and listed in `runtime-image.json`. It is outside the selected functions and is not evidence of observed bytes. Snapshot SHA-256: `2269a72b142fb731d9251d4db26812d67e3106beb58d1b5cad68bbf33073d6cd`.

Ghidra raw importer configuration: base `0x400000`, processor `x86:LE:32:default`, compiler spec `windows`. Broad automatic analysis is disabled for this first probe; known entry points are disassembled and decompiled explicitly by `tools/ghidra/GridProbe.java`.

| Entry VA | Validation |
|---|---|
| `0x004b3960` | Pseudocode contains a bounded 32-byte format helper, explicit NUL at byte 31; agrees with the observed call and instructions |
| `0x0049d760` | Pseudocode calls that helper and traverses/removes a keyed object; generated types include artifacts and require review |
| `0x00bf6e1a` | Pseudocode shows buffer/format-argument checks and forwarding to the formatting routine |
| `0x00c01650` | Pseudocode reads a format-string argument; has type-propagation/overlapping-global warnings |

The outputs prove useful decompilation, not recovery of original source or correctness of every inferred type. Original symbols are unavailable. Derived pseudocode stays under `local/phase1/decompilation/`; the saved project is `local/phase1/ghidra-project/grid-runtime.gpr`.

Commands from the project root:

```powershell
$python = 'C:\Users\debros\.cache\codex-runtimes\codex-primary-runtime\dependencies\python\python.exe'
& $python tools\export_runtime_image.py local\phase0\dumps\grid.exe_261006_001718.dmp --out-dir local\phase1\runtime
.\tools\run_ghidra_probe.ps1
# Reopen an existing imported project:
.\tools\run_ghidra_probe.ps1 -Existing
```

The exporter refuses to overwrite an existing snapshot. The wrapper selects JDK only for its process and restores `JAVA_HOME` afterwards. The post-script has been compiled and run by Ghidra.

### Process Monitor

Capture command: `Procmon64.exe /AcceptEula /Quiet /Minimized /BackingFile <private startup.pml> /Runtime 20`, followed by a Steam launch. Export: `/OpenLog <startup.pml> /SaveAs <startup-all.private.csv>`. The capture and export completed successfully. The driver/tool worked even though the spawning shell reported a non-administrator token; no claim is made about the precise elevation path. The monitor was terminated after capture/export.

The raw capture includes other system activity and remains private. `tools/summarize_procmon.py` streams the exported CSV and writes only GRID rows to `startup-grid.csv` plus a structured summary. Recorded counts: **2,052,174 total events**, **1,006,217 GRID events**, PID **3444**. The capture covers approximately 00:31:41–00:31:59 on 6 October, local time, and ends while GRID is querying display configuration. No GRID Process Exit appears in this capture; it is not the complete crash timeline.

Confirmed successful opens/reads include:

- `win_000.nfs`
- `system/applicationMemoryMap.xml`, `system/updateMemoryMap.xml`, `system/renderMemoryMap.xml`
- the user's `hardwaresettings/hardware_settings_config.xml`
- `system/hardware_settings_restrictions.xml`, `system/hardware_settings_options.xml`
- original Bink, D3DX9 and XInput libraries

The run includes many repeated video-registry queries, 656 unsuccessful `d3d.dll` probes in SysWOW64, and local DLL probes that are followed by successful system-library loads. A missing user-level `hardware_settings_restrictions.xml` probe also has a successful installation-level restriction-file access. These are observations; none has been established as the cause. Access-denied and other result codes require context rather than automatic classification as fatal errors. Instrumented startup may be substantially slower than the uninstrumented baseline.

### Native debugger

The pinned package includes x86 and x64 GUI debuggers and headless launchers. The x86 launcher supports `-pid`, `-c`, `-cf`, `-userdir`, `-workingDir` and `-help`. Its pinned source was read to verify the stdin command interface and `exit` handling; saved at `local/phase1/x64dbg-headless-source.cpp`.

Two actual GRID probes were performed:

1. **Late attachment, PID 4300:** attach succeeded at `EIP=0x00c01796`; the debugger confirmed `0xc0000005`, read address `0x10`. A subsequently set cleanup breakpoint was not hit, because execution had already passed it. Evidence: `x32dbg-startup.log`, `x32dbg-probe.json`.
2. **Pre-initialized debugger, PID 34196:** attached earlier at `EIP=0x76fa8ae9`, then set a hardware execution breakpoint at `0x0049fd2d`. The target did not hit it within the probe's bounded wait; the debugger was detached and exited. Evidence: `x32dbg-startup-early.log`, `x32dbg-probe-early.json`. This proves earlier attachment, not successful observation of the call or the initiating failure.

`tools/probe_debugger.py` refuses an existing GRID session, launches the original through Steam, attaches only to that new process, records results and detaches/exits in cleanup. No on-disk executable patch was made. Hardware breakpoints are chosen because loader writes can overwrite a software breakpoint placed too early.

Next debugger work: give the instrumented process a sufficiently long monitored startup interval, or break closer to the suspect object's creation/failure, and record the first initialization failure before cleanup. Do not report the earlier call-site breakpoint as validated yet.

## Decisions

- Prefer the existing JDK if compatible with the selected Ghidra release. Do not install a duplicate merely because Java is missing from PATH.
- GRID is x86. Use an x86 debugging session even when the host or debugger launcher is 64-bit.
- Protected on-disk `.text` differs from runtime bytes. A static project on the original binary is useful for identity/imports but cannot be assumed to decompile the runtime crash code correctly.
- Keep original executables, loaded-memory samples and derived decompilation private under `local/`.
- Rust/MSVC setup is now validated; graphics/audio/physics libraries will be selected when their concrete workload is established.
- Immediate research tools and native compilation work. A dedicated unpacked-PE project/loader trace and reference driving remain pending, so full Phase 1/2 exit criteria are not marked complete.

Primary references: [Ghidra releases](https://github.com/NationalSecurityAgency/ghidra/releases), [x64dbg releases](https://github.com/x64dbg/x64dbg/releases), [Microsoft Process Monitor](https://learn.microsoft.com/en-us/sysinternals/downloads/procmon), [Rust installation](https://rust-lang.org/tools/install/).

## Later compatibility dependencies and private static reference

Installed official portable NTCore 4GB Patch 1.0.0.1, Steamless release 3.1.0.3 and GridMTFix v0.3 resources for owner-authorized isolated experiments. CLI file-version field for Steamless reports 3.1.0.0. Source URLs, local hashes, unsigned status and actual run outcomes are in [memory-patch research](COMPATIBILITY_MEMORY_PATCHES.md). These old downloads provide no upstream asset digests; do not claim publisher-hash verification.

Steamless identified SteamStub variant 2.1 in the purchased executable and produced a private unpacked copy. This is an additional static-analysis reference; the original Steam installation remains unchanged. Its SHA-256 and derived manifest variants are recorded in that report. A per-process legacy-codepage variant survives the bounded startup probes; menu/race verification remains pending.

Owner subsequently confirms that the legacy-codepage variant reaches the main menu. Race/driving remains untested; this improves the original-game reference without completing every Phase 1/2 capability.

Earlier debugger target PID 34196 was later found alive with `Steam Error`; it was matched to our saved PID/start time and closed before compatibility probes. The previous empty-process snapshot did not guarantee that it remained closed.

## Native build installation checkpoint

On 6 October 2026, compiler inventory again found no Rust/Cargo/MSVC. The Winget WindowsApps alias could not execute. Started official installers using `tools/install_native_build_tools.ps1`:

- VS 2022 Build Tools release-channel bootstrapper from `https://aka.ms/vs/17/release/vs_buildtools.exe`, valid Microsoft signature, with VCTools, x86/x64 tools and SDK component `Microsoft.VisualStudio.Component.Windows11SDK.26100`. Target `C:\BuildTools\GRID`; no automatic restart. Component IDs checked against [Microsoft's directory](https://learn.microsoft.com/en-us/visualstudio/install/workload-component-id-vs-build-tools?view=vs-2022).
- Rustup from its official x86_64 MSVC distribution, published SHA-256 verified. Requested minimal profile, rustfmt and Clippy, no persistent PATH modification. Current download reports Rust 1.99.0; pin actual version after installation/build validation.

Both installers are still running at this checkpoint. Source/provenance JSON, logs and eventual result JSON: `local/tools/native-installers/`. Do not mistake a partial installation tree or successful download for a tested native toolchain. Check exit codes, then run Cargo and a native smoke build.

Later cleanup check: Rust installation completed with exit code 0, no reboot requested (`rust-result.json`, 01:20:31 local). Cargo/native build validation has not run. MSVC result was still absent at that check; retain its in-progress status until inspected.

## Native build validation — resumed session

The preceding installation checkpoints are historical. Both installers completed with exit code 0: Rust at `2026-10-05T22:20:31Z`, MSVC at `2026-10-05T22:25:41Z`. VS reports a complete, launchable installation and no reboot required.

| Component | Actual validated version |
|---|---|
| Rust | `rustc 1.99.0 (b940084d7 2026-09-28)`; LLVM 23.1.1; x86_64-pc-windows-msvc |
| Cargo | `1.99.0 (5f94df478 2026-08-27)` |
| VS Build Tools 2022 | 17.14.41 (September 2026), installation version 17.14.37710.0; `C:\BuildTools\GRID` |
| MSVC tools | 14.44.35207 |
| Windows SDK | 10.0.26100.0 |

The private `local/native-smoke` Cargo program built, linked and printed `GRID_NATIVE_BUILD_OK`, exit 0. Evidence: `local/tools/native-installers/{build-validated,vswhere-validated}.json`. The first public resource workspace subsequently built and passed six synthetic tests, formatting and Clippy with warnings denied. Actual GRID integration: 222 inspected files accepted.

`rust-toolchain.toml` pins 1.99.0 with rustfmt/Clippy; the named version was installed and tested rather than relying on a moving stable alias. No persistent PATH change was made. For PowerShell commands add `C:\Users\debros\.cargo\bin` to the current process PATH. Cargo discovers the installed MSVC linker. Bevy is not selected/installed yet. OneDrive reported an incremental-cache hard-link warning and copied files instead; compilation succeeded.

The separate unpacked-PE project now imports/saves correctly and supports targeted decompilation of two car/track candidates. Its bounded broad analysis remains partial; exact project identity, candidate addresses, provenance and limitations are in [loader research](LOADER_RESEARCH.md).

## Verified macro runtime

Installed official portable AutoHotkey 2.0.29 after bounded inventory found no existing installation. Runtime reports 2.0.29; pinned ZIP SHA-256 `b2d0200724a6b6ad22c965c939c5e5a2c64a35d1ccb455a3ca3f8ce415c5a296` matches the [official release digest](https://github.com/AutoHotkey/AutoHotkey/releases/tag/v2.0.29). Private executable `local/tools/autohotkey/AutoHotkey64.exe` has no Authenticode signature; publisher-digest verification is the provenance check used here. No system installer, driver or file association was added. Source metadata: `local/tools/autohotkey-source.json`.

`tools/install_research_tool.ps1 -Tool autohotkey` supports the pinned portable package. Independently authored `tools/grid_macros.ahk` and guarded `tools/run_grid_macro.ps1` are operational: menu navigation, bound hotkey, throttle, combined throttle/right and pause demonstrated. PowerShell parsing and actual script execution pass; the Rust input helper remains separately untested. See [macro setup](MACRO_SETUP.md).

Procmon 4.11 also completed the bounded race-load capture and native CSV export (exit 0), followed by streaming analysis. Detailed counts, verified resource hashes and coverage limits: [reference dependencies](REFERENCE_DEPENDENCIES.md).

## Live debugger and controlled numerics — 7 October

Installed x32dbg headless release 2026.05.27 is validated with disposable x86 breakpoint/detach/survival tests and twelve actual GRID placement-boundary captures. Explicit pause left a verified thread suspend count of one in a failed trial; guarded recovery restored menus. Upstream [pause-race fix PR 3906](https://github.com/x64dbg/x64dbg/pull/3906) supports this interpretation. The official latest release API still returns the installed version. Capture now supports `--arm-running`; original GRID survival after the successful capture remains unverified. [Detailed trials and limits](LIVE_SPAWN_CAPTURE.md).

Existing MSVC/Rust/Ghidra/Python tools build and execute isolated marker and outer dynamics probes. Debug/release Rust outer arithmetic agrees in 139 controlled cases; [dynamics contract](VEHICLE_UPDATE.md). Nothing newly installed for these continuations. Earlier statements about Bevy not yet being selected are historical; current pinned viewer is Bevy 0.19.1.

The same strict MSVC/SSE2 mapper now runs supplied-impulse (205 cases), conditional suspension (225 cases), point-response (253 cases), conditional wheel-coupling (192 cases) and coupled substep/contact/travel-stop (212 cases) helpers, all exactly matching Rust debug/release. Guarded read-only live context inspection and a bounded 2,000 ms throttle sequence also completed; profile files unchanged and display config restored. Exact tool versions and numerical scope remain recorded in [vehicle update](VEHICLE_UPDATE.md). No additional installations.

Supplied-state pose prediction (226 cases) and conditional two-pass finalization (200 cases) now match original whole helpers in debug/release; 62 project tests and Clippy pass. Same tools/versions, no new installations. [Scope and evidence](VEHICLE_UPDATE.md).

The initial suspension reader and unstubbed wheel initializer now compare 44 sources /968 words exactly in both build profiles, while 24 guarded runtime observations explicitly retain three changed fields. Existing tools reused; 63 tests and Clippy pass. New bounded validator `tools/validate_suspension_initialization.py`.

Preload (216 cases), suspension setup subset (200), range/default helpers (88), and combined retained-runtime chain (24 observations) now pass exact debug/release comparisons. **66 tests** and Clippy pass. All existing tools reused. Windows installer-name heuristic blocked the initially named setup probe before execution; renamed `suspension-prepare-probe.exe` runs without elevation. Detailed provenance and limits in [vehicle update](VEHICLE_UPDATE.md).

## Android ARM64 Rust target — 16 October 2026

Installed Rust std for `aarch64-linux-android` with rustup 1.29.1 for the pinned toolchain `1.99.0-x86_64-pc-windows-msvc` (`rustup target add aarch64-linux-android`; official rustup distribution, which verifies component hashes itself). It is used only for `cargo check`/`clippy --target aarch64-linux-android` into ignored `local/platforms/target-android`. No Android NDK, SDK, JDK, Gradle or cargo-ndk is installed. `grid-app` therefore stops at the NDK clang that blake3 and the GameActivity glue need. See [platforms and input](PLATFORMS_AND_INPUT_RESEARCH.md) section 1.1. The SSE measurement probes in `local/platforms/sse-approx/` were built with the same pinned 1.99.0 toolchain; nothing else was installed.

## Temporary automatic-sleep prevention

`powershell -NoProfile -File tools/keep_awake.ps1 -Minutes 90` starts or renews this
checkout's temporary Windows SystemRequired power request. Use it during active agent work
and long builds/captures; renew before its deadline if work continues. Do not renew an idle
heartbeat merely to keep a stopped task awake. Choose up to240minutes for a known long job.
The display may turn off; power-plan settings are unchanged. The request expires automatically
or disappears if its worker exits. `-Stop` releases within five seconds; `-Status` reports the
worker and lease under ignored `local/keep-awake/`. A live worker/request does not prove a
build is still active. This prevents automatic sleep, not a deliberate Sleep command, restart
or power failure. Windows accepted creation/activation on the graphics PC; a six-second lease
expired and its worker exited. `powercfg /requests` required an elevated prompt, so that
independent listing was not obtained; no administrator change is needed for this helper.
