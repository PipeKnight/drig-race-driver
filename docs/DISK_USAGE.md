# Disk usage and cleanup plan

Measured on 16 October 2026 by Claude Code during the disk cleanup session. One GiB equals 2^30 bytes. Windows Explorer displays these values as GB. Sizes here are logical sums of file lengths. After hard-link deduplication, measure actual savings using the free space on C:, since the logical size and disk usage diverge.

**The owner approved steps 1–3 on 16 October and they are complete.** Section 0 records the outcome. Sections 1–6 describe the measurements taken before cleanup. Steps 4 and 5 remained unapproved and were skipped.

## 0. Cleanup completed on 16 October after owner approval

By the time the owner approved the cleanup at about 13:30, the set of sessions had changed. The worktrees were checked again before deletion.

- New sessions were already running in `magical-cray-9a9c70` and `race-rules-f55c64` ("Port the original AI respawn" and "Fix the five grid-soak findings"). Their `target/` directories were kept even though they were on the approved list.
- The coordinator had already removed `kind-brahmagupta-b1272e` and `tick-performance-e9334e`.
- Only `second-circuit-03a7ea` was idle.

| Action | GiB freed | Verification |
|---|---:|---|
| Removed `.claude/worktrees/second-circuit-03a7ea/target` | 0.03 | — |
| Removed `target/debug` from the main checkout. Active builds used `--release`. The last change to `target/debug` was at 05:12 on 15 October. | 16.48 | `target/release/grid-app.exe` had the same SHA-256 before and after, `BF771586F78E902D83093ABD475D5E023EAF575FA6B0E531C47B8D268D582191`. The coordinator had rebuilt it after the morning measurement. |
| Deduplicated `local/behavior` with `tools/dedup_hardlinks.py --apply`, covering files of at least 64 KiB in 86 minutes. | **63.04** | Linked 101,968 files with zero errors. There were 508,796 files before and after, zero leftover `.dedup-tmp` files, and zero MD5 mismatches against the pre-deduplication table in a random sample of 2,000 linked paths. `local/behavior` occupied 15.41 GiB of unique storage at 78.46 GiB logical. |
| **Total freed by this session** | **79.55** | |

Free space on C: rose from 79.6 GiB in the morning to 164.9 GiB. Seven concurrent project builds and the coordinator's worktree removals also affected this measurement. Measuring the directories directly gives a more precise estimate of this cleanup's contribution. Linked-file report: `local/disk/dedup-behavior-applied-20261016.tsv`.

The cleanup kept active sessions' `target/` directories, roughly 5 GiB of duplicates smaller than 64 KiB, uncited runs (step 4), and Ghidra copies (step 5).

Hard-linked paths share one file. **Write new captures to new directories.** Editing a capture in place changes all of its linked paths. Deleting a single path is safe.

## 1. Summary

| Item | GiB | Classification |
|---|---:|---|
| All of `local/` | 86.23 | |
| — `local/behavior/` (4,488 records, 509,000 files, including 76 GiB of `.bin` files) | 78.46 | Evidence with extensive duplication |
| — Rest of `local/` | 7.77 | Evidence and tools |
| Main checkout `target/` | 22.10 | Rebuildable |
| — `target/debug` | 16.48 | Rebuildable |
| — `target/release` (contains the playable `grid-app.exe`) | 5.62 | Keep |
| All `.claude/worktrees/*` | 62.51 | |
| — Worktree `target/` directories | 60.09 | Rebuildable |
| Source, `.git`, docs and tools | 0.03 | |
| **Entire project directory** | **≈170.9** | |

C: had 79.6 GiB free out of 931 GiB.

The session added three measurement tools. Their default mode reads files.

- `tools/disk_report.ps1` summarizes disk usage or lists child directories with `-Children <dir> -Tsv <file>`. It enumerates files via .NET. On this machine, Git Bash `du` hung for more than 10 minutes.
- `tools/classify_behavior_captures.py` separates cited and uncited `local/behavior` records. See section 4.
- `tools/dedup_hardlinks.py` finds byte-identical files. The default is a dry run. With `--apply`, it replaces copies with hard links. See section 5.

Private measurement tables under ignored `local/disk/`: `local-sizes-20261016.tsv`, `behavior-sizes-20261016.tsv`, `behavior-classified-20261016.tsv`, `worktree-sizes-20261016.tsv`, `target-sizes-20261016.tsv`, `candidates-B-uncited-siblings-20261016.tsv`, and `dedup-behavior-20261016.tsv`.

## 2. OneDrive

Observations:

- Known Folder Move redirected the Windows Documents folder to a Cyrillic-named directory under `C:\Users\debros\OneDrive` with `KfmFoldersProtectedNow=3584`. This was a personal account using client version 26.183.0920.0005.
- The `OneDrive.exe` file-sync client was stopped. Startup was disabled with `StartupApproved\Run\OneDrive = 03`. The last file-sync log under `logs\Personal\SyncEngine-*.odl` was dated **19 November 2025**.
- The `Reassembly` folder and all sampled files lacked cloud attributes. OneDrive-managed files differed. For example, `a.cpp` in the Documents root showed `0x401620` (ReparsePoint + Offline + RecallOnDataAccess), while `Reassembly` showed only `0x10`. The project directory was created on 6 October 2026, after the client stopped.
- The project was not uploading at the time of the check. It was still inside a folder managed by OneDrive. If the client resumed manually, through an update, or from Office, it could start scanning and uploading about 170 GiB, including hundreds of thousands of small files and frequently changing `target/` directories.
- `OneDrive.Sync.Service.exe` (PID 8360, started 16 October at 03:45) was running separately. It had read 523 GiB and written 20 GiB since starting. It was reading around 249 MB/s at measurement time. It wrote 4,927 `logs\ListSync\Local\NucleusLocal-*.odl` files totaling 4.5 GiB under `%LOCALAPPDATA%\Microsoft\OneDrive\logs`. The source of those reads is unknown. The file-sync logs and project attributes had not changed, so the data does not establish a connection to this directory.

Recommendations in order of reliability:

1. **Move the project outside OneDrive**, for example to `C:\Dev\Reassembly`. Personal OneDrive cannot exclude one subfolder of a backed-up Documents folder. Deselecting it in **Choose folders** removes the local copy. Move the project while sessions are stopped, run `git worktree repair`, and update the sessions' working directories. This includes the Codex worktree at `C:\Users\debros\.codex\worktrees\grid-graphics\Reassembly`, whose `.git` file points to the main checkout's `.git/worktrees`. The `launchers/Play GRID *.cmd` shortcuts use the relative prefix `%~dp0` and need no edits.
2. If the project stays put, leave the OneDrive client stopped and move bulky files outside OneDrive. Section 7.1 covers Cargo's `build-dir`. A junction can move `local/` later. The sync client skips junctions inside OneDrive, but this arrangement is fragile.
3. If `OneDrive.Sync.Service` continues to use the disk heavily, the owner can review the OneDrive settings. Those settings affect the system and account and were left alone during this check.

## 3. Worktrees and sessions

Snapshot around 06:00 on 16 October from `git worktree list` and the app's session list.

| Worktree | Unarchived session | Status | `target/`, GiB | Decision |
|---|---|---|---:|---|
| `ai-mistakes-research-155035` | Build a headless chaos soak harness | **Active** | 11.93 | Keep |
| `visual-damage-e76524` | Input abstraction and gamepad support | **Active** | 8.76 | Keep |
| `second-circuit-ff31ab` | Make physics CPU-independent | **Active** (per coordinator note) | 5.44 | Keep |
| `magical-cray-9a9c70` | Contain per-car tick failures | Idle | 21.44 | Clear `target/` |
| `race-rules-f55c64` | Research other platforms and input methods | Idle | 4.55 | Clear `target/` |
| `kind-brahmagupta-b1272e` | Remove the ±1000 m damage domain | Idle | 4.08 | Clear `target/` |
| `tick-performance-e9334e` | Audit runtime hard limits | Idle | 3.86 | Clear `target/` |
| `second-circuit-03a7ea` | Archived sessions only | Archived | 0.03 | Clear `target/`. The checkout has seven uncommitted changes. |
| `C:\Users\debros\.codex\worktrees\grid-graphics` | Codex graphics | — | — | **Keep** (outside the project) |

Idle worktrees stay available for resumed sessions. Only their rebuildable `target/` directories are removed. `second-circuit-03a7ea` has uncommitted edits to `grid-opponent-race.rs`, `entity_geometry.rs`, `lap_progress.rs`, `lib.rs`, `source_vehicle*.rs` and a new `route.rs`. Its HEAD was already in `main`. Removing the whole worktree needs a separate owner decision. First save `git diff` under `local/`. The worktree holds only 0.04 GiB there.

## 4. `local/behavior` (78.46 GiB)

The probe run directories use names such as `*-debug-*`, `*-release-*`, `*-draft-NN`, `*-final-NN` and `*-fNNN-regression-NN`. Each has raw `.bin`, `.input` and `.expected` dumps from the original and the port, plus a small `validation.json` summary. There are also 379 probe executables and artifacts (`*-probe.exe/.obj/.pdb`, about 0.03 GiB altogether, many cited) and 480 Ghidra output directories named like `20261006T…Z` (about 0 GiB).

`tools/classify_behavior_captures.py` searches references in `PROJECT_LOG.md`, `AGENTS.md`, `docs/` and `tools/` across the main checkout, all eight worktrees and the Codex graphics checkout, plus the shared session notes. It expands lists such as `{debug,release}` and matches `*` patterns.

| Class | Records | GiB | Meaning |
|---|---:|---:|---|
| Cited | 2,511 | 56.05 | The name appears in the records. Of these, 1,009 records (46.75 GiB) are cited solely through a file in the directory, usually `validation.json`. |
| Uncited, with another cited run in the same series | 387 | 21.19 | Drafts (11.59 GiB), `final-01` superseded by a cited `final-02` (6.72 GiB), and numbered runs with no suffix (2.88 GiB). None had changed since 14 October. |
| No cited record in the series | 1,590 | 1.22 | Unknown. Keep by default. |

Probe checks establish that the debug, release and native files for a run and repeated runs such as `final-01`, `final-02` and `fNNN-regression` are byte-identical. MD5 hashing of every file at least 4 KB with a same-sized candidate covered 337,999 files and 77.98 GiB in 34 minutes (`local/disk/dedup-behavior-20261016.tsv`). It found 71,581 distinct contents. **Exact copies account for 68.16 GiB of 77.98 GiB (87%).** Of that, 27.33 GiB matches across directories and the rest repeats within one directory.

For step 4, almost all uncited run files match cited ones. After deduplication, deleting their 21.10 GiB of files would free only **0.97 GiB**. Deduplication accounts for nearly all the savings and preserves the evidence.

## 5. Rest of `local/` (7.77 GiB)

| Folder | GiB | Contents | Decision |
|---|---:|---|---|
| `reference-race/load-20261006-0128` | 1.79 | Process Monitor log with a 1.28 GiB `.pml` and a 0.49 GiB `.csv`. Cited 23 times. | Keep |
| `phase1` | 1.50 | 0.89 GiB `startup.pml` and CSV. Cited. | Keep |
| `tools` | 0.78 | Installed tools, including a 0.53 GiB `ghidra.zip` | Keep |
| Seven 238 MB copies of the Ghidra project `grid-unpacked.rep`. The primary copy is in `phase3/ghidra-project`. Other copies are in `tyre-smoke/kickup-driver/ghidra-copy`, `prop-pool`, `platforms-input`, `ground-effects/skidmarks/ghidra-copy`, `dynamic-props` and `driving-assists`. | 1.63 | The copies were made while other sessions locked the primary project. Decompilation output is stored separately. | Six copies could be removed (**1.40 GiB**). Keep the primary `phase3` copy. |
| `phase0/dumps/grid.exe_261006_001718.dmp` | 0.37 | Process dump | Keep |
| Private shortcut files `body-contact-directions.bin`, `body-impact-parameters.bin`, `deformation-parameters.bin`, `ai-driver-characteristics.tsv`, `compatibility/grid-unpacked.exe` | Small | Needed to play | **Keep** |

NTFS compression was tested on a copy as a way to retain the files. `compact /exe:lzx` gave **1.3:1** on three `carried-geometry-regression` dumps (ZIP gave 0.69). The floating-point data in the `.bin` dumps compresses poorly, so deduplication saves more space.

## 6. Cleanup plan for owner approval

| Step | Action | GiB | Risk | Recovery |
|---|---|---:|---|---|
| 1 | Remove `target/` from idle and archived worktrees `magical-cray-9a9c70`, `race-rules-f55c64`, `kind-brahmagupta-b1272e`, `tick-performance-e9334e` and `second-circuit-03a7ea`. | **33.96** | Low. These files can be rebuilt in a few minutes when the session resumes. Immediately before deletion, recheck session status and look for Cargo or rustc processes. | Rebuild |
| 2 | Remove the main checkout's `target/debug`. Keep `target/release` with `grid-app.exe` (SHA-256 `C34FFE71…8458093`). | **16.48** | Low. The next `cargo test` in the main checkout rebuilds from scratch. The playable version is unaffected. | Rebuild |
| 3 | Deduplicate `local/behavior` with hard links (`tools/dedup_hardlinks.py --apply`). On a test copy, six of nine dumps were linked, all nine MD5 hashes were identical before and after, and a repeat run found no remaining work. | **68.16** | Low. All paths, bytes, references and hashes are preserved. Editing a shared file in place affects every linked path. Capture tools write once and create new directories. | Copy the files back |
| 4 | Delete 387 uncited runs from already cited series (`candidates-B-uncited-siblings-20261016.tsv`). | 21.19 logical, **0.97** actual after step 3 | Medium. Deletion is irreversible. No record cites these directories and a cited run of the same series remains. | Rerun the probe on the original game |
| 5 | Delete six Ghidra project copies. | 1.40 | Low to medium. A copy can be made from `phase3`, but an idle session may rely on its own copy. | Copy |
| — | **Deferred:** keep only `validation.json` in cited directories and discard the raw `.bin` files. | Up to 46.75 logical | High. Rechecking the result would require running the original game again. | None |
| Later | Remove `target/` for the three active sessions once they finish or are archived. | 26.13 | Low | Rebuild |

Steps 1–2 total **50.4 GiB**, leaving evidence intact. Including step 3 brings the estimate to **118.6 GiB** and reduces the project directory from about 171 to 52 GiB. Step 4 was discouraged after step 3 because it irreversibly removes evidence for just 0.97 GiB.

The owner's order was to do rebuildable steps 1 and 2, then the approved capture steps. Preserve the Steam installation, Codex worktrees, private shortcut files, evidence identified by pinned hashes, `target/release/grid-app.exe` and active sessions' `target/` directories.

## 7. Prevention

The owner approved the following and the coordinator implemented them on 16 October (F328): `build-dir`, the dev profile, the retention rules in `AGENTS.md`, and clearing `target/` on session archival.

1. **Cargo `build-dir` outside OneDrive.** Add this to `~/.cargo/config.toml`:

   ```toml
   [build]
   jobs = 4
   build-dir = "C:/cargo-build/{workspace-path-hash}"
   ```

   Tested on 16 October with Cargo 1.99.0 in a scratch project. Intermediate `deps`, `incremental` and `build` files move to `build-dir`. The final `.exe` stays under `target/`. The shortcuts and `tools/update_prototype.ps1` still find `target/release/grid-app.exe`. The path hash gives each worktree a separate directory, so sessions avoid contending with one another. The change causes a one-time rebuild. A shared `CARGO_TARGET_DIR` would force sessions on different revisions to wait for the build lock and then rebuild each other's artifacts. Removing a worktree leaves its directory in `C:\cargo-build` orphaned. Manual cleanup was missed in practice and orphans took 82 GiB by 19 October. `tools/prune_build_dirs.ps1` now handles them (section 9).

2. **Reduce debug information.** `.pdb` files account for 9.0 of 16.5 GiB in the main checkout's `target/debug` and 10.4 of 18.2 GiB in `magical-cray`. The proposed `Cargo.toml` change affects all sessions and requires a rebuild, so it was an owner decision.

   ```toml
   [profile.dev]
   debug = "line-tables-only"
   [profile.dev.package."*"]
   debug = false
   ```

   Generated code and determinism are unaffected. The estimated reduction in debug directory size is roughly half. It was not measured at this point.

3. **Worktree lifecycle.** When the coordinator archives a session, remove its worktree's `target/`. If its branch is merged and the checkout is clean, remove the worktree too with `git worktree remove`. Run `tools/disk_report.ps1` daily.
4. **Capture retention under `local/`.**
   - Run `tools/dedup_hardlinks.py` on new captures immediately after verification. Identical debug, release and native captures or repeated runs then use no additional storage.
   - Once a cited `final` exists, retain only `failure.md` and `validation.json` for `draft-NN`. Remove the raw `.bin` files.
   - Apply the same rule to a superseded `final-01` when `final-02` is cited.
   - Retain cited evidence in full.
   - Weekly workflow: `disk_report`, then `classify_behavior_captures`, then the candidate list for the owner to approve.
5. **Probe output.** A separate tool change could make probes save raw dumps only for mismatches and record hashes for matches.

## 8. Uncertainties

- The uncited classification comes from searching for textual file names. A directory can be misclassified if a reference uses an unrecognized form, for example when a script builds the name from fragments. For that reason, step 4 requires separate approval and follows step 3.
- The active or idle status was recorded around 06:00 on 16 October and checked again before any deletion.
- The load attributed to `OneDrive.Sync.Service` was observed without an established cause.

## 9. Orphaned build directories (19 October 2026)

The owner reported low disk space on C: again. The coordinator measured it around 02:20 on 19 October. **56.5 GiB** of 931 GiB was free.

| Item | Logical GiB | Ownership or type | Decision |
|---|---:|---|---|
| All of `C:\cargo-build` | 141.4 | Project | |
| — 14 live checkouts: main, 10 session worktrees, `local/lemans/base-src` and two Codex worktrees | 56.6 | Project | Keep |
| — **22 orphaned directories with no live checkout** | **81.9** | Project | Removed 20 (74.0 GiB). Kept two less than six hours old. |
| — `seed`, `perf-android` | ≈2.9 | Project | Keep |
| `local/`, including `behavior` at 78.5 GiB logical and about 15 GiB actual after 16 October deduplication | 92.8 | Project | Keep |
| `.claude/worktrees/*` source and final executables under `target/` | 8.9 | Project | Keep |
| `%TEMP%\claude` session directories from before the OneDrive move | ≈7.4 | Project | The permission classifier initially prevented deletion of other sessions' shared scratch directories. After owner approval, removed 20 directories and freed 6.81 GiB. Free space reached 131.7 GiB. |
| `%LOCALAPPDATA%\NVIDIA\DXCache` | 64.3 | Driver shader cache accumulated from the owner's games since April | Keep |
| `%LOCALAPPDATA%\Google\Play Games\…\userdata.img` | 512 logical | Sparse file occupying 0.66 GiB | Keep |
| `~/.codex/worktrees` | 18.0 | Codex | Keep |

The `%TEMP%\claude` directories contain background-task logs of 1.6 and 0.75 GiB, Ghidra project copies and `vd-target`. The newest files date to 16 October.

**Cause.** F328 gives each checkout a separate `C:\cargo-build\{workspace-path-hash}`. During session archival, the coordinator removed `target/` and the worktree. Since F328, only final executables live under `target/`. The 2–11 GiB per checkout of intermediate build output stays in `C:\cargo-build` after `git worktree remove`. Build output from temporary worktrees used for checks was left behind too. The manual cleanup described in section 7.1 had been missed.

**Matching.** For every checkout from `git worktree list`, `cargo metadata --format-version 1 --no-deps --offline` reports its `build_directory`. Other directories matching `XX\<14 hex>` count as orphans. Their contents alone cannot identify the owner because the dep-info files store relative source paths.

**Implemented.** `tools/prune_build_dirs.ps1` defaults to a dry run and deletes with `-Apply`.

- It discovers live directories through `git worktree list` and `cargo metadata`.
- An orphan with a file newer than `-MinIdleHours` (six hours by default) is retained because a scratch project outside a worktree could be building there.
- It preserves `seed` and other named directories.
- `-ForWorktree <path> -Apply` removes the build directory for one checkout. Run it **before** `git worktree remove`.

The dry run matched the manual inventory. Applying it removed 20 directories totaling 73.97 GiB across `01, 2b, 48, 4b, 6c, 77, 80, 81, 9c, a0, a7, aa, be, e0, ea, f9` and both entries in `fe`. Their last changes were between 15:00 on 16 October and 15:22 on 18 October. It also removed seven empty parent directories. The six-hour rule retained the following two directories for the next run.

- `21\038a71657892fc`: 3.80 GiB, modified on 18 October at 22:18.
- `7d\2d85bebf568e06`: 4.11 GiB, modified on 18 October at 23:07.

C: had **125.3 GiB** free afterward. Three test builds ran in live worktrees during cleanup and their directories were preserved.

**Prevention.**

- On session archival, run `prune_build_dirs.ps1 -ForWorktree <worktree> -Apply` before `git worktree remove`.
- Periodically, the coordinator runs `prune_build_dirs.ps1 -Apply`.
- `AGENTS.md` records the rule.

### Size cap: `tools/cap_build_dirs.ps1` (owner, 7 December 2026)

`prune_build_dirs.ps1` removes only orphans. Build dirs of checkouts that still exist are live
to it, so they were never removed. On 7 December `C:\cargo-build` held 230 GB:
- 57 build dirs of Codex staging checkouts (`~/.codex/worktrees/grid-graphics-delivery/Reassembly/local/source-staging/*`), 149 GB, about 3.2 GB each;
- four Claude worktrees, 10 to 22 GB each;
- Codex's main checkout, about 12 GB.

The owner set a cap of 150 GB for all agents. The cap is 150 GiB (1024³ bytes).

**Rules.**
- `cap_build_dirs.ps1` measures every folder under the root. It uses compiled enumeration, not du over C:.
- At or under `-LimitGB` (150) it stops.
- Over the limit, it evicts until the total is at or under 80 % of the limit (`-TargetRatio`, hysteresis), in this order. Each step takes the least recently used first, by the newest file:
  1. orphans;
  2. `debug` and `{triple}\debug` profile dirs inside live build dirs (we build release only);
  3. whole live build dirs.
- It never touches:
  - `seed`, `cap-build-dirs`, the lock folders or any other folder not named `{2 hex}\{14 hex}`;
  - a dir with a file changed in the last 2 h (`-MinIdleHours`);
  - the build dir of a live holder or queue waiter of the build, gpu or push lock;
  - a build dir from which a process is running;
  - any tree that contains a junction or other reparse point (`refuse`, as in L10).
- Sources and worktrees are never touched, only build dirs.
- After an eviction, the checkout's next cargo command rebuilds. On an empty build dir, `tools\seed_build_dir.ps1` restores the dependencies in seconds.
- The delete checks live in `tools/build_dir_lib.ps1`, which `prune_build_dirs.ps1` now shares.
- Dry run by default; `-Apply` deletes. One run at a time (`run.lock`).
- Each run writes its output to `C:\cargo-build\cap-build-dirs\last-run.txt` and one verdict line to `cap.log` there.
- `-SelfTest` builds a synthetic root in %TEMP%. It checks the order, the hysteresis, the recent, holder, named and junction cases, and that a run under the limit evicts nothing.

**Triggers.**
- `tools/build_lock.ps1` starts `-Apply -Quiet` detached on a lock acquisition when the stamp is older than 30 min. The build is not delayed (docs/TOOLCHAIN.md, "Build lock").
- The Windows scheduled task **"DRIG cap build dirs"** runs `C:\Dev\Reassembly\tools\cap_build_dirs.ps1 -Apply -Quiet` hourly. It runs under the current user with no admin, through `conhost --headless`, so no window opens. Register it again with `cap_build_dirs.ps1 -RegisterTask` from any checkout; the task always points at the main checkout's copy, so that checkout must have the script.

The first numbers are in [F1148](../log/F1148.md).

## 10. Graphics session retention (owner instruction, 25 October 2026)

At the end of every graphics work session, inspect its own worktree and record
free space before/after plus an exact deletion manifest. Search log/, docs/ and
local/handoff/ for each capture folder before deleting evidence. Keep cited
captures in full and retain cited PNGs. For superseded uncited runs, keep logs,
validation/summary/failure notes and representative PNGs; retire raw rgba16f,
intermediate binary dumps and copied build artifacts. Archive builds with source
revision and SHA-256 rather than retaining an executable in each capture folder.
Current playable launcher targets/dependencies and SDK sources remain working;
they are runtime inputs, not disposable archived builds. Never remove the private
original-game executable as though it were a rebuildable Rust artifact.

Run tools/dedup_hardlinks.py --apply on retained immutable capture folders.
Identical logical bytes linked together are not extra physical savings; report
actual disk free-space change separately, since other sessions can affect it.
Keep a manifest of retired artifact paths, sizes and SHA-256 before removal.
Do not edit hardlinked captures in place. Do not touch C:/Dev/Reassembly/local,
Steam, or build directories of other checkouts. Existing prune-before-worktree-
removal rules continue to apply; routine capture cleanup does not remove a live
worktree or its build directory. G278 records the first graphics sweep.


### Windows junction safety (G278 incident)

`os.walk(..., followlinks=False)` alone traverses Windows directory junctions.
The cleanup tool now prunes directory symlinks/junctions explicitly and refuses a
linked root. The isolated NTFS control verifies both refusal and actual ordinary
hardlinking while external fixture inode/content remain unchanged. Inventory and
cleanup must use the same no-junction boundary, including nested asset overlays.

The first graphics per-folder sweep exposed this defect in the existing tool:
527 aliases were introduced through the clear-sky asset overlay into the original
Steam installation. Exact byte contents are preserved, but link topology changed.
The prepared byte-preserving undo is blocked by automatic approval review under
the owner's original-installation no-touch rule; explicit owner approval remains
required. Do not treat cleanup as fully resolved until that correction is handled.
All targets, SHA and actual reports remain in the private G278 cleanup evidence.

## 11. Idle worktrees and real sizes (3 November 2026)

Explorer and `tools/disk_report.ps1` count every NTFS hard link in full, so `local/` looked like 80 GB while it held 29.7 GB on disk (`local/behavior`: 68.7 GB logical, 15.0 GB physical after the hard-link dedup). Reports give the physical size as well, counting each file id once.

Finished sessions' worktrees are retired, not kept: once a session has had no activity for 7 days, has no tracked changes and no commits outside origin/main, the weekly report lists it, and after the owner's OK the coordinator zips its `local/` into `local/worktree-evidence/<name>/local.zip` (files up to 50 MB, no exe/pdb/so/apk/dll/spool, with a `NOT-COPIED.tsv` manifest and `local/handoff/` unzipped), prunes its build dir, removes the worktree and archives the session. The first run retired ten worktrees and freed 31 GB (F-entry "Ten idle worktrees retired").

## 12. Who fills the disk: `tools/disk_audit.py` (26 November 2026)

The owner often asks whether Claude or Codex filled the disk. `py -I tools/disk_audit.py` answers it in about 20 s, read-only.
- It measures every checkout. The owner comes from the path: `.claude/worktrees` is Claude, `~/.codex/worktrees` is Codex, the main checkout is shared.
- It maps each checkout to its build dir under `C:/cargo-build` with `cargo metadata`. A build dir that no live checkout uses is listed as `orphan` and can be removed with `prune_build_dirs.ps1`.
- It also measures `local/*`, `E:/DRIG-local`, the Claude data folders (`~/.claude`, Temp/claude, the desktop app data), the Codex data folders (`~/.codex/sessions` and the rest), the toolchains and Temp.
- Hard-linked files under `local/` and `target/` count once.
- Each run saves a snapshot in the main checkout's `local/disk-audit/` and prints the growth per entry since the previous run, plus the bytes written in the last `--recent` hours (default 24). This shows the source of a sudden fill even on a first run.
- The last line is the verdict: free space on C:, the bytes written per owner, and the top writer.

First run, 26 November 2026, with C: at 24.9 GB free of 931 GB:

| Owner | Size, GB | Written in 24 h, GB |
|---|---:|---:|
| Claude | 117.1 | 42.8 |
| Codex | 106.7 | 26.0 |
| Shared (main checkout, seed, E:) | 68.4 | 1.1 |

- Each active worktree's build dir is 4–23 GB. Release builds and the Android targets go there, so the APK series wrote 13–14 GB each night in the GPU and phone-executor build dirs.
- The largest single entries:
  - the Codex worktree `grid-graphics-delivery`: 55.9 GB, with its staging checkouts under `local/source-staging`;
  - `~/.codex/sessions`: 16.9 GB of rollout logs;
  - the build dir of the idle `mac-perf` session: 23.0 GB.

### 12.1 All repositories and agent projects (26 November 2026, later the same day)

The owner asked to cover Codex's other projects, their repositories and sessions, and every repository on the PC. The script now does this, in about 30–55 s:
- It finds repositories in two ways:
  - a shallow scan for `.git`: C:/ and E:/ two levels deep, the home folder, Documents, OneDrive, `~/source/repos`;
  - every folder the agents list as a project: `[projects.'…']` in `~/.codex/config.toml`, the `projects` keys of `~/.claude.json`, and the working folder (`cwd`) in the first record of every Codex session.
- Repositories are grouped by their git common dir, and `git worktree list` gives each one's checkouts. Folders under `<repo>/.claude/worktrees` and `~/.codex/worktrees` that git no longer lists are shown as `(unregistered)`.
- Another repository's main checkout belongs to the agent that works there, if only one agent does.
- Each checkout's build dir is mapped with `cargo metadata`, so build dirs of other Rust repositories are no longer orphans.
- Agent project folders outside every repository are measured as `<agent> folder: <path>`.
- The session logs are split by project:
  - Codex sessions by the `cwd` of their first record. Codex stores older sessions as `.jsonl.zst`; their first line is decompressed with Python 3.14's `compression.zstd`.
  - Claude transcripts by matching the `~/.claude/projects` folder name against each known path, with every character other than A–Z, a–z and 0–9 replaced by `-`.
- A new "By project" table sums every entry by repository or agent folder. The snapshot also lists the repositories found.

Run of 26 November 2026, 16:15, after the `mac-perf` build dir was deleted (C: 44 GB free):

| Project | Size, GB | Written in 24 h, GB |
|---|---:|---:|
| Reassembly (this project, all checkouts, build dirs, `local/`, E:, sessions) | 250.6 | 62.9 |
| `C:/Dev/Decomps/toca-race-driver-3` (Codex) | 126.8 | 12.0 |
| `C:/Dev/Rehancer` (Codex) | 23.4 | 0.0 |
| `Reassembly under the OneDrive Documents folder` (the old project folder, not a repository; Codex sessions) | 11.6 | 4.4 |
| `~/Documents/Codex` (Codex scratch folders and their sessions) | 2.1 | 0.0 |

By owner: Codex 257 GB (38 GB written in 24 h), Claude 94 GB (41 GB), shared 68 GB (1 GB).
- Codex's other projects are its largest share. The single largest checkout on the PC is Codex's `toca-race-driver-3`: 127 GB, 12 GB written in 24 h.
- 11.4 GB of Codex session logs are still filed under the old OneDrive project path.

## 13. Debug build dirs and the low-disk threshold (2 December 2026, L05 and L06)

Items L05 and L06 of docs/LEFTOVER_AUDIT_2026-12-02.md (F1118).

**L06: why build dirs hold `debug/`.** The seed (`C:\cargo-build\seed`) holds only release artifacts. A measurement on 2 December with WizTree and `local/bundle-t/debug_audit.py`: the `debug/` subfolders of all build dirs held 27.9 GiB; `release/` held 81.6 GiB. Three build dirs held all of it:
- 13.09 GiB: the `mac-perf` worktree;
- 9.60 GiB and 5.24 GiB: two Codex `grid-graphics-delivery` checkouts.

Their test executables are the grid-app integration tests (`atmosphere_ssao_bind_groups` and others), `grid_android` and `grid_app`. That is the target set of `cargo td -p grid-app`. Until L06 the `td` alias was `test --tests` in the dev profile, and AGENTS.md recommended it "while working". Every worktree that used it compiled all of Bevy again in debug: 5 to 13 GiB per build dir, plus the compile time. Plain `cargo test`, `check` or `clippy` without `--release` do the same.

Fix: `td` is now `test --release --tests` (.cargo/config.toml), so it reuses the seed. AGENTS.md and docs/TOOLCHAIN.md say to use the release profile for every cargo run. The existing `debug/` folders belong to live worktrees; the daily cleanup does not delete them, because the owner authorized only orphans and stale temp folders. They go when their worktree is archived (`prune_build_dirs.ps1 -ForWorktree`).

**L05: the daily cleanup had no free-space threshold.** On 30 November C: had 6.7 GiB free, and the daily task (`reassembly-daily-disk-cleanup`) deleted nothing: there were no orphans, and the consumers were live worktrees. It also skipped the run entirely on a day without commits or builds. The new rule:
- below 20 GiB free on C:, the run counts as a low-disk run, even on a day without activity;
- a low-disk run deletes orphans idle for more than 1 h (`-MinIdleHours 1`) instead of 6 h, and nothing else;
- it measures the five largest build dirs (with their `debug/` and `release/` split and owning worktree) and the five largest `local/` folders with WizTree;
- its record and answer begin with a low-space message reporting the free GiB on drive C. The three largest consumers follow so the coordinator and owner can see what used the space.

The task prompt lives outside the repository (`~/.claude/scheduled-tasks/reassembly-daily-disk-cleanup/SKILL.md`), and only the coordinator or the owner can change it. The drafted prompt for this rule is in `local/bundle-t/cleanup_prompt.md` in the bundle T worktree.

**L10: junction safety.** Since 2 December, `prune_build_dirs.ps1` refuses to walk or delete any build dir that is a reparse point or contains one. It also deletes only `C:\cargo-build\<2 hex>\<14 hex>` folders whose parent is the build root, and prints `refuse <dir> <reason>` for anything else. The check was ported from Codex's commit 4621f80b (the G278 junction incident, section 10).

## 14. Cold evidence in the HSE cloud archive (7 December 2026)

**`local/behavior` is no longer on this PC.** `E:\DRIG-local` (about 57 GiB logical, all of it cited `local/behavior` evidence, section 4) no longer exists. It was packed on 5 and 6 December into 17 ZIPs, 23,356,562,436 bytes in all, one per folder `R:\HSE\Projects\drig\archives\2026\e-drig-import-<12 hex>\e-drig-import-<12 hex>.zip`. The `local/behavior` junction in the main checkout and the junctions `clever-shaw-adfaed`, `phone-proxy-9a74e5` and `strange-chatelet-50e865` in `local/worktree-evidence` still point there and now dangle. Do not delete through them or recurse into them; a tool that walks `local/` must skip reparse points.

Member names start at `behavior/...`, which is `local/behavior/...` without the `local/` prefix. Each ZIP embeds `__hse_e_import_manifest.jsonl` with one JSON line per member: `Relative`, `Bytes`, `Ticks` (the original modification time) and `Sha256`. Checked on `e-drig-import-623392f59e2b`: 3,279 `behavior/` members, 3,879,930,419 logical bytes in a 352,640,200-byte ZIP.

To restore one cited run:
1. Find the ZIP. Read the member list or the manifest of each ZIP (Python `zipfile.ZipFile(path).namelist()` reads only the central directory) and look for `behavior/<run>/`.
2. Extract only those members to a new folder outside the junction, for example `local/behavior-restore/<run>/`.
3. Check each file's SHA-256 against its manifest line before you use it.

Never recreate `E:\DRIG-local` or the junction targets by hand.

Claude's October evidence in `local/`, two cold folders of the `mac-perf` worktree and most of `local/worktree-evidence` followed on 7 December into `R:\HSE\Projects\grid\evidence\2026\2026-12-07-*`. The log entry "Archive cold Claude local evidence to HSE" lists the batches and what stayed local. Those ZIPs use `local/...` member names and embed `_archive_inventory.json` (path, bytes, SHA-256); restore works the same way.
`tools/restore_archive_zip.py` restores these ZIPs: it extracts members under `--dest` at their member path, checks each file's SHA-256 against `_archive_inventory.json`, never overwrites a different file and takes `--only <prefix>` for part of a ZIP. For example, `py -I tools/restore_archive_zip.py --dest . --only local/driving/ R:/HSE/Projects/grid/evidence/2026/2026-12-07-main-local-october/driving.zip` run in the main checkout puts `local/driving/` back. The cloud copy is the only copy: the second local copies under `D:\backup\Grid-claude-cold` were deleted on 10 December 2026 after each ZIP's cloud copy matched its manifest by size and SHA-256 (log entry "Delete the D:\backup copies of the HSE evidence ZIPs").

**The research copy of the game, `C:\Users\debros\Tools\grid-research\grid-compat`, is archived too (owner approval, 7 December 2026).** Many docs and tools launch or read `grid-compat\grid.exe` there (docs/OWNER_ASSISTED_TESTING.md, docs/COMPATIBILITY_MEMORY_PATCHES.md, docs/REFERENCE_DRIVING_INPUT.md, docs/GAMEPLAY_RECORDING_GUIDE.md, the `tools/capture_grid_*` and `tools/read_grid_*` scripts). Restore it before any of them, to the same non-Cyrillic path:

    py -I tools/restore_archive_zip.py --dest C:/Users/debros/Tools R:/HSE/Projects/grid/evidence/2026/2026-12-07-grid-compat

Members are named `grid-research/grid-compat/...`; one ZIP per top folder (`grid-compat--cars.zip`, `grid-compat--audio.zip`, ...) plus `grid-compat--_files.zip` for the files at the top, including `grid.exe` and its two variants. After the restore, `grid.exe` must hash to `B1DA1B2D9469FB0C973DBAAAD29B230C1567F212C54DE849326F80B4AECE34A6`. The ZIPs exist only in the cloud; their D: copy was deleted on 10 December 2026. The original Steam installation is untouched.

**Cold Codex evidence followed on 10 December 2026** (owner's decision of 9 December). 359 cold folders of `C:\Users\debros\.codex\worktrees\grid-graphics-delivery\Reassembly\local\{graphics,reference,source-staging}` are in `R:\HSE\Projects\grid\evidence\2026\2026-12-09-codex-local\codex-<bundle>.zip`. Member names are `grid-graphics-delivery/Reassembly/local/...`. There is no D: copy. To restore one folder:

    py -I tools/restore_archive_zip.py --dest C:/Users/debros/.codex/worktrees --only grid-graphics-delivery/Reassembly/local/graphics/<folder>/ R:/HSE/Projects/grid/evidence/2026/2026-12-09-codex-local

The log entry "Archive cold Codex local evidence to HSE" lists what stayed on C: and why.

**On 11 December 2026 two more batches followed.**

- `R:\HSE\Projects\grid\evidence\2026\2026-12-11-worktree-evidence-1211\worktree-evidence--<name>.zip` holds the `local.zip` of the eight worktrees retired that day, each stored whole as the single member `local/worktree-evidence/<name>/local.zip`. Their `handoff/` folders and `NOT-COPIED.tsv` stay in `local/worktree-evidence/<name>/`.
- `R:\HSE\Projects\grid\evidence\2026\2026-12-11-main-local-cold\<folder>.zip` holds 51 October folders of the main checkout's `local/` that no tracked code reads.
- Both batches use the same inventory format and restore the same way, for example `py -I tools/restore_archive_zip.py --dest C:/Dev/Reassembly R:/HSE/Projects/grid/evidence/2026/2026-12-11-main-local-cold/opponents.zip`. There is no local copy.
- The log entry "Archive retired worktree ZIPs and cold local folders to HSE" lists the folders and what stayed on C: and why.
- `R:\HSE\Projects\grid\evidence\2026\2026-12-12-small-cold\<folder>.zip` (12 December) holds `mac`, `mac-logs`, `mac-traces`, `android-logs`, `gog-93` and `sortmodes`, which no code reads.
- `R:\HSE\Projects\grid\evidence\2026\2026-12-13-worktree-evidence-1213\worktree-evidence--<name>.zip` (13 December) holds the `local/` folders of three retired worktrees (gracious-jackson-b482ec, replay-loop-silence, row162-stats-camera) as members `local/worktree-evidence/<name>/local/...`. Their `handoff/` folders stay in `local/worktree-evidence/<name>/local/handoff/`.
- `R:\HSE\Projects\grid\evidence\2026\2026-12-13-codex-archived-sessions\archived-sessions-<first day>--<last day>.zip` (13 December, owner's approval) holds all 42 Codex rollouts that were in `C:\Users\debros\.codex\archived_sessions` (23 September to 8 December). They are private transcripts: they live only in the HSE cloud and never in the repository. Members are `archived_sessions/<rollout file>`, so `py -I tools/restore_archive_zip.py --dest C:/Users/debros/.codex <zip>` puts them back where Codex reads them. Most are already `.jsonl.zst`, so the ZIPs store them uncompressed. The batch went up in four runbook runs of at most 5.2 GB each because the 50 GiB working budget had about 15 GB free. `~\.codex\sessions` (live sessions) was not touched.
- **14 December (owner's approval, private data included):** five folders of the main checkout's `local/` moved to the HSE cloud. Members keep their `local/...` path, so `py -I tools/restore_archive_zip.py --dest C:/Dev/Reassembly <zip>` puts them back where they were. Executables, libraries and scripts (exe, dll, pdb, so, sys, msi, bat, cmd, ps1) stay on C: and are not archived.
  - `R:\HSE\Projects\grid\evidence\2026\2026-12-14-graphics-from-d\<group>.zip` holds `local/graphics-from-d` (cited by F1350). Its 157 exe/dll/pdb files stay in place, next to `ARCHIVE-LOCATION.md`.
  - `R:\HSE\Projects\grid\evidence\2026\2026-12-14-worktree-archive\` holds `local/worktree-archive`: `worktree-archive.zip` for the top level and one `worktree-archive--private--<run>.zip` per run folder of `private/`. The junction `private/ordinary-f1164-main-delivery01/local` was skipped.
  - `R:\HSE\Projects\grid\evidence\2026\2026-12-14-procmon-phase1-reference-race\` holds `local/phase1` and `local/reference-race`: Process Monitor PML and CSV, the `*.private.*` files included.
  - `R:\HSE\Projects\grid\evidence\2026\2026-12-14-d-drive-restricted-20261210\` holds the 16 ZIPs and three inventories of `local/d-drive-restricted-20261210` as they were (not repacked). Copy them back into that folder to restore. Their contents were scanned before the upload: no keys or tokens, only library code from a Python virtual environment.
- **19 December (owner's approval):** 15 finished study folders of the perf session's worktree (`.claude/worktrees/mystifying-mccarthy-29f8de/local/`: spoiler, q39, q39s, q39t, row420, row446, row449, row450, row452, row456, pr112, prep, fps-cut, scratch-blink, evidence; `playtest` was empty) moved to `R:\HSE\Projects\grid\evidence\2026\2026-12-19-perf-a-cold\`: 394 ZIPs, one per folder or run group, 7,259 files, 20.17 GB. Restore with `py -I tools/restore_archive_zip.py --dest <checkout> <zip>`; members keep their `local/...` path. The SHA-256 manifests (`manifest-perfa-p1..p4.json`) and the retire lists are in the main checkout's `local/disk-cleanup-20261219/`. Its 45 executables, PDBs and scripts (1.71 GB) stay in place. The live folders of row 469 (perf-l03, row469, handoff, pipeline-cache, prepush) were not touched.
- **20 December (owner's choice):** the cold OpenCode cockpit captures in the main checkout's `local/graphics-open-code-20261210/` (23 folders: cockpit-batch*, cockpit-charger-*, cockpit-warm-*, lacetti-moving-stores03/04, shibuya-g428-ao-source01 and others, cited by F1328 and F1542 to F1547) moved to `R:\HSE\Projects\grid\evidence\2026\2026-12-20-graphics-open-code-cockpit-cold\`: 208 ZIPs, 6,628 files, 82.59 GB. Restore with `py -I tools/restore_archive_zip.py --dest C:/Dev/Reassembly <zip>`; members keep their `local/graphics-open-code-20261210/...` path. The manifests (`manifest-cockpit-p1..p14.json`) and the retire lists are in the main checkout's `local/disk-cleanup-20261219/`. The 94 executables, DLLs, PDBs and scripts (6.04 GB) stay in place (F1627).
- **22 December (owner's approval):** OpenCode's `C:\Dev\shibuya-night-light-parity01\local\lighting-integration01`, `02` and `03` moved to `R:\HSE\Projects\grid\evidence\2026\2026-12-22-shibuya-lighting-integration\` (119 ZIPs, 21,896 files, 83.68 GB; restore with `--dest C:/Dev`). The main checkout's `local/worktree-evidence/codex-grid-next-render-plan-20261215` moved to `R:\HSE\Projects\grid\evidence\2026\2026-12-22-codex-grid-next-render-plan-evidence\` (35 ZIPs, 9,609 files, 15.12 GB; restore with `--dest C:/Dev/Reassembly`). Cited files and text up to 1 MiB stay in place as well, beside an `ARCHIVED_TO_HSE.md` note in each folder. The 229 executables, DLLs, PDBs and scripts (11.21 GB) stay in place. Records in the main checkout's `local/disk-cleanup-20261222/` (F1659).
- **24 December:** `local/refl440` moved to `R:\HSE\Projects\grid\evidence\2026\2026-12-24-refl440\` (71 ZIPs, 2,418 files, 3.13 GB). The small worktree folders of `local/worktree-evidence` moved to `R:\HSE\Projects\grid\evidence\2026\2026-12-24-worktree-evidence\` (51 ZIPs, 227 files, 0.37 GB). Restore with `--dest C:/Dev/Reassembly`. Cited crops and text up to 1 MiB stay in place, beside an `ARCHIVED_TO_HSE.md` in each folder. Records in the main checkout's `local/disk-cleanup-20261224/` (F1768).
- **25 December (owner's approval, check recordings only):** recordings from four sources moved to `R:\HSE\Projects\grid\evidence\2026\`: `2026-12-25-shibuya-night-light-evidence` (63 ZIPs; from OpenCode's `C:\Dev\shibuya-night-light-parity01\local`; restore with `--dest C:/Dev`), `2026-12-25-graphics-open-code` (39 ZIPs), `2026-12-25-spatial-audio-q4` (3 ZIPs) and `2026-12-25-driving-ai-rows` (1 ZIP; restore these three with `--dest C:/Dev/Reassembly`). 19,030 files, 68.24 GB removed from C:. Source, patches, notes, scripts, executables and text up to 1 MiB stay in place, beside an `ARCHIVED_TO_HSE.md` index in each source. Records in the main checkout's `local/disk-cleanup-20261225/` (F1828).
- **26 December (owner's request, Codex and OpenCode leftovers):** six checkouts were removed and `local/graphics-open-code-20261210` was reduced to its notes. The captures named by the log or docs are in `R:\HSE\Projects\grid\evidence\2026\2026-12-26-*` (six folders, 23 ZIPs, 13,660 files, 24.38 GB). Unpublished branches, uncommitted files, stashes and notes are in the main checkout's `local/codex-opencode-saved-20261226/`, whose `README.md` maps every archived folder to its ZIP and restore command (F1888).
- **27 December (owner's request, more room on C: and D:):** `local/driving/ai-milan-20261223`, `ai-sanfran-20261223` and `ai-field-20261222` are in `R:\HSE\Projects\grid\evidence\2026\2026-12-27-driving-ai\` (9 ZIPs), `local/driving/cameras-20261224` in `2026-12-27-driving-cameras\` (2), and the phone recordings of the android-notes worktree in `2026-12-27-android-notes\` (3): 3,432 files, 14.28 GB. Restore all of them with `--dest C:/Dev/Reassembly`; each source has an `ARCHIVED_TO_HSE.md` that says what stayed. The 187 old test programs kept beside the 14 December archives (`local/graphics-from-d`, `local/worktree-archive`) were deleted; their paths, sizes and SHA-256 are in `%LOCALAPPDATA%\PetProjectArchive\Receipts\2026-12-27-old-codex-test-builds-deleted.tsv`. The last files of `D:\Grid-render-scratch` are in `2026-12-27-grid-render-scratch\` (section 15). Log entry F1952.
- **28 December:** the phone recordings `apk/phone-owner/hunt` and `h-1227` of the android-notes worktree (the runs of F1931, F1941 and F1972) are in `R:\HSE\Projects\grid\evidence\2026\2026-12-28-android-hunt\` (3 ZIPs, 419 files). Restore with `--dest C:/Dev/Reassembly` (F1952).
- **28 December:** 16 more pictures of `local/driving/cameras-20261224/shots` are in `R:\HSE\Projects\grid\evidence\2026\2026-12-28-driving-cameras\heads-part01.zip`; restore with `--dest C:/Dev/Reassembly` (F1952).
- **28 December:** the derby recording `race_d.*` of `local/driving/ai-field-20261222` is in `R:\HSE\Projects\grid\evidence\2026\2026-12-28-driving-ai-derby\derby-part01.zip`; restore with `--dest C:/Dev/Reassembly` (F1952).
- **28 December, weekly move:** the October run folders of `local/soak`, `soak-fixes`, `lemans/runs`, `playtest` and `runtime-limits-audit/route-extents`, the run folders of `loading-events-F1032` and `loading-assets-F1033`, and the phone logs `local/android/phone-*` up to 1 December are in `R:\HSE\Projects\grid\evidence\2026\2026-12-28-main-local-cold\` (8 ZIPs, 1,536 files); restore with `--dest C:/Dev/Reassembly` (F1992).
- **29 December:** `starts` and `shots` of `local/driving/derby-20261228` (F2011, F2023) are in `R:\HSE\Projects\grid\evidence\2026\2026-12-29-driving-derby-starts\derbykit-part01.zip`; restore with `--dest C:/Dev/Reassembly` (F1952).
- **2 January 2027 (owner's request):** five batches in `R:\HSE\Projects\grid\evidence\2027\`: `2027-01-02-codex-opencode-leftovers` (the last Codex and OpenCode files of `local/`, old `playtest` and `prepush` logs, `local/archived-sessions`), `2027-01-02-contacts-recordings`, `2027-01-02-garage-derby`, `2027-01-02-wsl-saved` and `2027-01-02-opencode-temp`. Restore with `--dest C:/Dev/Reassembly` (the last one with `--dest C:/`); the source folders in the project have an `ARCHIVED_TO_HSE.md` (F2194).
- **2 January 2027, by day:** finished records of nine sessions and the main checkout in `R:\HSE\Projects\grid\evidence\2027\` (`2027-01-02-main-records`, `-cut-content-dlc`, `-android-rows`, `-phone-races`, `-perf-a`, `-perf-b`, `-audit-records`, `-settings-shots`, `-exterior-look-1` to `-3`); contents in F2212. Eight more batches in the afternoon (`-gpu-passes`, `-spectators`, `-garage-look`, `-garage-shadows`, `-ray-tracing`, `-original-audio`, `-career`, `-ai-lines`): F2220. Pipeline caches of finished runs (`<run>/data/pipeline-cache`) never go into the archive: delete them.

The two raw apitrace files of that area are stored as 512 MiB parts in `R:\HSE\Projects\grid\evidence\2026\2026-12-10-codex-apitrace\`. Each one has a sidecar `<folder>--<apitrace dir>--original.trace.inventory.json` that lists every part's offset, size and SHA-256, and the SHA-256 of the whole file. To restore one, copy its parts and its inventory into one folder, then join the parts in the inventory's order and check the result:

    py -I -c "import json,sys,hashlib;d,n,out=sys.argv[1:];i=json.load(open(d+'/'+n));h=hashlib.sha256();o=open(out,'wb');[(h.update(b),o.write(b)) for p in i['parts'] for b in [open(d+'/'+p['name'],'rb').read()]];o.close();print('sha ok' if h.hexdigest().upper()==i['sha256'] else 'SHA MISMATCH')" <folder> <inventory.json> <output.trace>

If opening a file on R: hangs, read it with `rclone --config "%APPDATA%\rclone\pet-projects.conf" copyto hse_archive:HSE/Projects/grid/evidence/2026/<batch>/<file> <local path>` (the archive runbook's config file, used where it is; do not copy it). The log entry "Cold Codex archive: restore test and apitrace parts in HSE" records the restore test.

**Frida leaves a helper folder per run in `%TEMP%`.** Every Frida-driven capture unpacks `frida-helper-*.exe` into `%TEMP%\frida-<hash>\` (about 35 MB). Runs that end by a kill leave the folder behind. By 12 December 177 of them held 6.2 GB. When no `frida` process runs, folders older than two hours are safe to delete; they are the quickest win when C: runs short.

## 15. Drive D: is for the cloud cache only (10 December 2026)

The owner decided that D: holds only the cloud cache:
- the Yandex Disk sync folder, `D:\YandexDisk-HSE`;
- the rclone cache, `D:\RcloneCache`;
- the staging folder of the cloud-archive runbook, `D:\PetProjectArchive-Staging`.

Project data stays on C:, and cold data goes to the HSE cloud archive (section 14). AGENTS.md carries the rule.

**All folders in the table below are gone since 27 December 2026.** D: holds no DRIG project files outside the cloud cache. Log entries and docs still cite `D:\Grid-render-scratch\...`; look for such a path in this order:
1. `R:\HSE\Projects\grid\evidence\2026\2026-12-27-grid-render-scratch\` holds what was left on 27 December: `material-coverage01`, `scenery-laser-source01` and `vehicle-day-shadow-receiver01` (2,593 files, 14.12 GB, 6 ZIPs; `trace05-part01.zip` is the 7.85 GB `native-lacetti-263-trace05/original.trace`).
2. `R:\HSE\Projects\grid\evidence\2026\2026-12-10-d-drive-evidence\` holds what Codex archived on 10 and 11 December, `near-world-f1152` included. The main checkout's `local/d-drive-cleanup-20261210/cloud-batches/*.delete.jsonl` lists each file with its batch.

Members of the 27 December ZIPs start at `Grid-render-scratch/`. Restore them to C:, never to D:, for example:

    py -I tools/restore_archive_zip.py --dest C:/Dev/Reassembly/local --only Grid-render-scratch/material-coverage01/pilot.log R:/HSE/Projects/grid/evidence/2026/2026-12-27-grid-render-scratch/scratch-part04.zip

The 92 programs and pipeline caches of that folder (1.69 GB) were deleted, not archived; `%LOCALAPPDATA%\PetProjectArchive\Receipts\2026-12-27-grid-render-scratch-programs-and-caches.tsv` lists them with SHA-256. 68 finished folders of `D:\PetProjectArchive-Staging` were removed too. Two of them held 98 audit records, now in the main checkout's `local/d-staging-records-20261206/`.

Between 5 and 9 December 2026 agents had put about 150 GiB of DRIG data on D:. None of it was an owner decision or recorded anywhere. Sizes measured on 10 December:

| Folder | GiB | Created | By | Content |
|---|---|---|---|---|
| `D:\Grid-render-scratch` | 102.3 | 6 Dec | Codex | capture scratch, all written in the last week; the largest folders are `near-world-f1152` (63.4) and `material-coverage01` (25.2) |
| `D:\Grid-private-archive` | 21.1 | 5 Dec | Codex | |
| `D:\Grid-cargo-build` | 9.5 | 6 Dec | Codex | cargo build dirs outside `C:\cargo-build`, so `cap_build_dirs.ps1` does not see them |
| `D:\Grid-source-staging` | 2.0 | 9 Dec | Codex | staging checkouts |
| `D:\Grid-toolchain` | 0.1 | 9 Dec | Codex | |
| `D:\backup\Grid-claude-cold` | 13.5 | 7 Dec | Claude | second local copies of the 7 December cloud ZIPs (F1152, F1161); deleted 10 Dec |
| `D:\backup\Grid-career-ui` | 0.4 | 6 Dec | OpenCode | second local copy of the F1144 cloud ZIPs; deleted 10 Dec |

- The `D:\backup\Grid-*` copies were deleted on 10 December 2026, each only after its ZIP's cloud copy matched its manifest by size and SHA-256 in a fresh Disk 4.0 cloud read. The HSE cloud now holds the only copy of these ZIPs.
- Codex empties its `D:\Grid-*` folders itself:
  - it archives cold runs to the cloud;
  - it reduces superseded runs to their summaries;
  - it moves its build dir and checkouts back under `C:\cargo-build` and the repo's `local/`.
- `D:\backup\ishtar-2026-12-01` belongs to another project and is not DRIG's.
