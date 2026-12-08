# Plan to move the project out of OneDrive (16 October 2026)

The project moved to `C:\Dev\Reassembly` on 17 October 2026 with the owner's approval. Claude completed steps 1–4 and the relevant parts of steps 6–7. Section 7 records what happened. Step 5 still required Codex to reconfigure its project, step 6 required the owner to open a new Claude session, and step 8 covered OneDrive.

This is the original plan. The owner coordinates Claude Code and Codex. Each step identifies who performs it and requires confirmation before the next step.

## 1. Why move the project?

- The project is in `Reassembly` under the Windows Documents known folder, redirected to OneDrive. OneDrive tracks changes to code, `local\` (tens of GB of captures and renders), `.claude\worktrees` (parallel Claude Code checkouts), and logs. On 16 October, Task Manager showed about 5% CPU use and continuous disk writes from OneDrive.
- The Cyrillic name of the Documents directory had already caused escaping issues in PowerShell, Git in Bash, and Python.
- Rust build intermediates already use `C:\cargo-build` (F328). The remaining files are still under OneDrive.
- **Destination.** `C:\Dev\Reassembly` is an ASCII path outside OneDrive on the same C: volume.

## 2. Dependencies on the existing path (16 October inventory)

| Item | Path dependency | Action |
|---|---|---|
| Main repository checkout | The directory itself | Move |
| Code, `tools\`, `.cmd`, `.cargo\`, `Cargo.toml`, and `AGENTS.md` | The 16 October search found no absolute project paths. Shortcuts use `%~dp0`. | No changes needed |
| Claude Code worktrees under `.claude\worktrees\*` (nine on 16 October) | Claude Desktop manages Git worktrees with absolute paths. | Finish and archive sessions, then remove the worktrees with `git worktree remove` before the move. |
| Codex worktree at `C:\Users\debros\.codex\worktrees\grid-graphics\Reassembly` on `codex/grid-graphics` | Its `.git` file points to `Reassembly/.git/worktrees/Reassembly` inside the redirected Documents folder. | Run `git worktree repair` after the move (step 5). Keep the Codex directory where it is. |
| Temporary session worktrees under `%TEMP%\claude\...` | Entries under `.git\worktrees` | Run `git worktree prune`. |
| Cargo build directories under `C:\cargo-build\<path hash>` | The hash depends on the checkout path, so the move gets a new directory. | Seed it from the old directory with `tools\seed_build_dir.ps1 -Source <old directory>` or rebuild. Remove obsolete directories after verification. |
| Main checkout `target\`, including `target\release\grid-app.exe` | Inside the project | Skip the directory during a copy. After the move, rebuild with `tools\update_prototype.ps1`. |
| Claude Code memory at `C:\Users\debros\.claude\projects\C--Users-debros-OneDrive-----------Reassembly\memory\` | The project path is the directory key. | Copy the memory files to the new key after the first session in `C:\Dev\Reassembly`. |
| Claude Desktop sessions | Each has a fixed working directory. | Archive old sessions. The owner opens `C:\Dev\Reassembly` as a project and starts a new coordinator session. |
| Scheduled task “Reassembly: weekly disk report” | Contains the project path. | Claude updates the path with `update_scheduled_task`. |
| Codex settings (project path in the app) | How Codex stores the path was unknown. | Codex checks and reconfigures its own project. |
| `PROJECT_LOG.md` and `docs\` entries with absolute evidence paths | Historical references | Preserve the records. Add a log entry explaining which prefix to substitute for paths recorded before the move. |
| `local\behavior` hard links (D001, `tools\dedup_hardlinks.py`) | **Robocopy expands hard links into individual copies**, adding about 68 GB. | Move within C: to preserve the links, or run `dedup_hardlinks.py --apply` after copying. |
| Steam, `C:\Users\debros\Tools`, `C:\Users\debros\.cargo`, and `.rustup` | Independent of the project path. | No changes needed |
| Windows Defender | Any existing exclusion for the project's `target` will point to the old path. | The owner updates the exclusion if one exists. |

On 16 October, the project tree had zero OneDrive Files On-Demand placeholders. All the data was available locally.

## 3. Procedure

### Step 0. Pause work (owner)

1. The owner tells Claude and Codex about the move.
2. **Claude** waits for active sessions to finish and push to `main`, then archives them. For unfinished sessions, save and push their work to branches before stopping. Keep new sessions queued until the move is complete.
3. **Codex** commits and pushes `codex/grid-graphics`, then stops. Codex decides whether to take, push, or leave the local `codex/f269-timed-lap-draft` branch (the F269 draft from a stash). Codex also decides whether to commit its G001/G002 lines from the main checkout's `PROJECT_LOG.md` to its branch or leave them uncommitted for the move.
4. The owner pauses OneDrive for 24 hours from the tray icon under **Pause syncing** and closes the game and prototype.

### Step 1. Check before moving (Claude)

- Run `git worktree list`, then `git status` in each worktree. Only deliberately retained changes should remain, including the Codex lines and `AI_CHOREOGRAPHER_CATCHUP_RESEARCH.md`.
- Record `git stash list`. Stashes are under `.git` and move with the checkout.
- Push all required branches. Verify that `git log origin/main..main` is empty.
- Remove archived Claude worktrees with `git worktree remove` and run `git worktree prune`.
- Measure the project and free space with `tools\disk_report.ps1`. On 16 October, C: had 127 GB free.
- Ensure that `cargo`, `rustc`, `grid-app`, and `grid` are stopped.

### Step 2. Move the project (Claude, after owner approval)

- **Option A (recommended). Move within C:.**
  - Run `Move-Item -LiteralPath (Join-Path ([Environment]::GetFolderPath('MyDocuments')) 'Reassembly') -Destination 'C:\Dev\Reassembly'`. Moving within one volume is a rename. It is immediate and preserves hard links.
  - Create `C:\Dev` first. The `target\` directory moves with the rest of the checkout and can be removed later.
  - When sync resumes, OneDrive will see that the directory is gone and move the cloud copy to its recycle bin, where it stays for about 30 days.
  - GitHub retains the source. Keep proprietary `local\` files out of cloud storage. If the owner wants a separate backup of `local\`, make it before step 2.
- **Option B. Copy and verify.**
  - Copy to `C:\Dev\Reassembly` with `robocopy /E /COPY:DAT /DCOPY:T`, excluding `.claude\worktrees` and `target`. Run `dedup_hardlinks.py --apply` at the new location.
  - Keep the old directory until step 8.
  - Allow temporary free space for about one project copy plus the expanded duplicates.

### Step 3. Repair Git at the new location (Claude)

- Run `git -C C:\Dev\Reassembly worktree prune`, then `git -C C:\Dev\Reassembly worktree repair "C:\Users\debros\.codex\worktrees\grid-graphics\Reassembly"`.
- Check `git -C "C:\Users\debros\.codex\worktrees\grid-graphics\Reassembly" status`, confirm that its `.git` file now contains `gitdir: C:/Dev/Reassembly/.git/worktrees/Reassembly`, and run `git worktree list`.

### Step 4. Build (Claude)

- Run `cargo metadata` in `C:\Dev\Reassembly` to find the new `build_directory`.
- Seed it from the previous main-checkout build directory with `tools\seed_build_dir.ps1 -Source C:\cargo-build\6c\ca670ce8604e98` if that build is complete. Otherwise rebuild.
- Run `tools\update_prototype.ps1`. The prototype builds into `C:\Dev\Reassembly\target\release` and its shortcuts use the new path.
- Run `cargo t -- --include-ignored` with absolute `GRID_*` paths under `C:\Dev\Reassembly\local\...`, run solo laps, and run `grid-soak quick`.

### Step 5. Reconfigure Codex (Codex)

- Point the project in the Codex app at `C:\Dev\Reassembly`.
- After `repair`, check the Codex worktree with `git status`, `git fetch`, a build, and `launchers/Play GRID Graphics.cmd`.
- Report to the owner.

### Step 6. Reconfigure Claude Code (owner and Claude)

- The owner opens `C:\Dev\Reassembly` in Claude Desktop and starts a new session.
- Claude copies memory from `...\projects\C--Users-debros-OneDrive-----------Reassembly\memory\` to the new project's memory and corrects paths in the notes.
- Claude updates the scheduled disk report to use the new path.
- Archive the old Claude sessions.
- The shared notes directory at `C:\Users\debros\AppData\Roaming\Claude\side-session-notes` is independent of the project location.

### Step 7. Record the move and clean up (Claude)

- Record the date, new path, prefix substitution for old paths, and verification results in `PROJECT_LOG.md`.
- Remove unowned `C:\cargo-build\<hash>` directories after identifying them with `tools\disk_report.ps1 -Children C:\cargo-build`.
- If the owner excluded the old `target` path in Defender, the owner updates the exclusion.

### Step 8. Resume OneDrive (owner)

- **Option A.** Resume syncing. The cloud project copy moves to OneDrive's recycle bin.
- **Option B.** Work in the new directory for several days, then remove the old one and resume syncing.

## 4. Rollback

- Before step 2, the project remains in its starting location.
- For option A, move the directory back, repeat `git worktree repair` for the Codex worktree, and reopen the old project in Claude Desktop. The OneDrive recycle bin retains the cloud copy for about 30 days.
- For option B, switch back to the old directory any time before step 8.

## 5. Risks

| Risk | Mitigation |
|---|---|
| Uncommitted session work could be lost. | Move only after all sessions finish or stop cleanly (step 0). Check `git status` everywhere (step 1). |
| The Codex worktree could lose its repository pointer. | Run `git worktree repair` in step 3. The Codex directory itself stays in place. |
| Copying could expand `local\behavior` duplicates by about 68 GB. | Use option A, or rerun `dedup_hardlinks.py` with option B. |
| OneDrive, Defender or another process may hold files open. | Pause OneDrive, close both games, and confirm Cargo is stopped. |
| Evidence links in the journal still point to the old path. | Record the prefix substitution in the journal. Keep the underlying files. |
| The new Claude session might miss the previous memory. | Copy the memory files in step 6. |

## 6. Estimated time

- Preparation (steps 0–1) depends on when current sessions finish, plus about 15 minutes of checks.
- Moving and recovery (steps 2–6) take about 30–60 minutes, mostly rebuilding and testing.
- Option B adds the time needed to copy tens of gigabytes.

## 7. What happened on 17 October 2026

- **Steps 0–1.** All Claude sessions finished and were archived. The worktrees were removed with `git worktree remove`. One required `robocopy /MIR` because its path was too long. Another was held open by stale wait loops from an ended session, which were stopped. The seven-file draft in the old `second-circuit-03a7ea` was preserved as commit `7ecd58f` on local branch `claude/second-circuit-03a7ea`, without a build or test run. `main` and `origin/main` both pointed to `5f7932a`. The owner paused OneDrive, stopped Codex and closed the game and prototype.
- **Step 2, adjusted option A.** The coordinator's Claude process was using the old directory as its working directory, so the root could not be moved as a unit. Each top-level item was moved within C: using `[IO.Directory]::Move` or `[IO.File]::Move`. Windows denied access to `.git` and `local` because directory handles were open. Their contents were moved with the same method, recursively. The old directory ended with zero files and only the empty directories `.git`, `.git\refs`, `.git\worktrees`, `local`, `local\behavior` and `local\behavior\wheel-carried-world-debug-20261011-draft-01`. Same-volume renames preserved the hard links. C: had 193.5 GB free.
- **Step 3.** Ran `git worktree repair` for both Codex worktrees (`grid-graphics` and `grid-graphics-integration`). Their `.git` files now point to `C:/Dev/Reassembly/.git/worktrees/...`. Ran `git worktree prune`. All eight stashes remained. `git fsck --connectivity-only` reported only ordinary dangling objects.
- **Step 4.** Seeded `C:\cargo-build\d3\8f5365618e7e50` from `6c\ca670ce8604e98` in two seconds (2.4 GB). `tools\update_prototype.ps1` with checks took 83 seconds. The physics and Bevy checks passed. See the log entry for `cargo t -- --include-ignored` with `GRID_*` paths under `C:\Dev\Reassembly\local`.
- **Step 6 (partial).** Copied Claude's memory to `C:\Users\debros\.claude\projects\C--Dev-Reassembly\memory` and updated the scheduled disk report. Opening a new Claude session from `C:\Dev\Reassembly` was left to the owner.
- **Pending.** Step 5 (Codex), removal of the empty old directory after closing the old Claude session, removal of obsolete `C:\cargo-build` directories, and step 8 (OneDrive).
