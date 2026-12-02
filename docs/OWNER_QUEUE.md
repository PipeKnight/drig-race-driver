# Owner queue: approved, deferred and waiting decisions

This is the one checked-in list of what the owner approved, deferred ("later", "after X") or is
asked to decide (F1042, 2026-12-01). It replaced plans that lived only in the coordinator's memory. Two
items were nearly lost that way: the main.rs split (row 143) and the HRTF decision for row 142.

Rules:
- When the owner approves, defers or queues something, add or update its row **in the same turn**.
  The **when** column says what starts it: `now`, `next free slot`, `after <event>`, `later`
  (no date: ask before starting) or `owner` (waiting on the owner's answer, test or look).
- A fidelity discrepancy goes into [FIDELITY_BACKLOG.md](FIDELITY_BACKLOG.md) as usual. Add it here only
  when the owner set its timing or approved a series of rows; then link the row ("row 142").
- Close an item by setting **status** to `done (F123)` or `dropped (owner, date)`. Do not delete the row.
- `waiting (owner ...)` only when no agent work is left in the item. When a session reports, every point of its
  "not done" list goes back to a session at once, or gets its own row with a reason the owner can see. An owner
  check never blocks agent work that does not depend on its answer (owner, 2026-12-02: HRTF and the Q5 leftovers
  had been parked behind owner tests).
- `py -I tools/owner_queue.py` prints the open items, together with the open backlog rows from owner
  requests and reports, grouped as: startable now, waiting on the owner, deferred, other.
  The coordinator runs it:
  - at the start of a session;
  - whenever a child slot frees up;
  - before telling the owner that a plan is finished.
  `--check` validates this table and fails when an open item links only to closed backlog rows.
  prepush runs `--check` when this file or the backlog changes.
- Status values: `open`, `in progress (<session>)`, `waiting (owner)`, `waiting (<event>)`, `done (F…)`,
  `dropped (…)`.

| id | since | item | when | status | where |
|---|---|---|---|---|---|
| Q1 | 2026-11-24 | Split `crates/grid-app/src/main.rs` into modules | after the FPS work | in progress (child session) | row 143 |
| Q2 | 2026-11-27 | Dirt 3 (2011) read-only study of what the original-era engine did later | after the phone series | done (F1043) | row 156 |
| Q3 | 2026-11-27 | The seven dev-process speed-ups (GPU lock, graph-based prepush tier, gate priority, log numbers at push, failed gates, nextest, merge queue) | after the weekly reset 2026-11-30 | done (F1046, F1047, F1048, F1090) | F993; F994 |
| Q4 | 2026-11-24 | Spatial audio as in the original: reverb zones, multichannel output, placed player-car voices, recorded check. Then the optional HRTF headphone mode the owner approved ("было бы очень здорово сделать даже лучше оригинала"). Start with row 154 | after release v0.1.0 (now past): next free slot | in progress (2026-12-02, spatial-audio: optional HRTF mode, Doppler and treble filter measured against original captures, then a short owner listening checklist; row 154 F1089, row 142 items 1-4 F1092) | row 154; row 142; row 72 |
| Q5 | 2026-11-19 | Distribution, high priority: few files per install, in-app update, release/debug split in the release and APK scripts, Linux test on real hardware | owner | in progress (2026-12-02: distribution session on player-build flag rejection, one Android APK, Android and macOS in-app update, an end-to-end update test without the owner; career session on the main-menu career entry and row 147; F1091 did the desktop code. minisign release key created by the coordinator on the owner's word, public key E4C77E9676D6711F, build-in and release signing with the distribution session. Owner: Linux hardware checklist, offline backup of the secret key) | row 130; row 131; row 132; row 135; docs/UPDATES.md |
| Q6 | 2026-11-19 | Original UI restoration, then rain, official DLC and cut content; the bloom/white-balance and HDR settings come with the UI work | after the FPS series | in progress (UI restoration, F1031+) | row 136; row 137; row 138; row 140; row 141 |
| Q7 | 2026-12-01 | Matched v0.1.0-vs-main crops (Le Mans, Istanbul) | after the original look is fully restored | waiting (original look) | F1040 |
| Q8 | 2026-12-01 | RecompLauncher entry in README "Featured in" (no badge), via the owner's README preview | after the listing goes live | waiting (listing) | F1040; docs/RECOMPLAUNCHER.md |
| Q9 | 2026-11-30 | GitHub Pages: the owner's personal site with sections, plus a DRIG page at /drig-race-driver/; 20 proposed GitHub topics not set | owner | waiting (owner: sections, language, go-ahead) | F1040 |
| Q10 | 2026-10-20 | Career event 13 rerun (Le Mans 24 Hours payout), approved with the robustness series; never rerun after F530 | next free slot | done (2026-12-02: payout matches routine B; results after an autopilot removal fixed) | F1000; F1093 |
| Q11 | 2026-11-09 | Owner look: Haruna waterfall and fog light-shaft cards (`god_rays.fx`) | owner (next prototype) | waiting (owner) | F758; row 107 |
| Q12 | 2026-11-05 | Owner confirmation for rows 114 (tree 3D/2D switch) and 119 (Washington void): probably covered by "Все прошлые проблемы вроде бы починены" on b6eaecae, never asked one by one | owner | done (owner, 2026-12-01: "Думаю, можно закрыть") | row 114; row 119 |
| Q13 | 2026-10-26 | Ray-traced reflections and DLSS upscaling (owner's graphics ideas) | later | open | docs/ROADMAP.md |
| Q14 | 2026-11-24 | 40+ FPS without dips on the Mac, after the Android goal | after the Android 40 FPS goal | open | row 97; row 98 |
| Q15 | 2026-10-31 | Race music ("музыку делаем в последнюю очередь") | later (last) | open | docs/MUSIC_RESEARCH.md |
| Q16 | 2026-11-09 | HUD stats pages: glyph slide-in per page and the grouped total score, left open by the hud series | next free slot | done (F1094: no slide in the original, total grouped; row 162 keeps the camera switch and stats lighting) | row 162 |
| Q17 | 2026-12-01 | Optional DRIG-only lamp light-volume halos, windscreen glints in the car env cube and streak bloom, proposed by the Dirt 3 study (nothing from Dirt 3 data) | after the Shibuya probe (Q18) | waiting (owner reopened the idea 2026-12-01 together with the Dirt 3 track import: "какие-то визуальные эффекты а-ля ореолы и блики"; the Shibuya probe is done and found that the import neither needs nor helps it, F1096; can start on the owner's word) | row 156; row 163; docs/DIRT3_STUDY.md |
| Q18 | 2026-12-01 | View-only probe of a Dirt 3 track import, Shibuya first ("Проба на Shibuya"); a drivable import of tarmac routes is decided after it | now | done (F1096, docs/DIRT3_TRACK_IMPORT.md; owner 2026-12-02: the drivable import is deferred, see Q27) | row 163; docs/DIRT3_STUDY.md |
| Q19 | 2026-12-01 | Codex builds first in the build and gpu lock queues ("Необходимо сборки от Codex поднять в самое начало очереди ... Сегодня так нужно делать, потому что надо израсходовать квоту там до конца дня"); other waiters are parked behind Codex and OpenCode entries | today, until local midnight 2026-12-01 | done (F1053; `tools/lock_front.py` stopped at its 23:59 deadline with no waiter parked, F1088) | tools/lock_front.py |
| Q20 | 2026-12-01 | Pause of all Claude work that needs the build or gpu lock ("Давай тогда притормозим пока с тобой всю работу, раз всё равно из-за блокировок сегодня не получится продвинуться ... После полуночи я дам команду, когда мы возобновим работу"); the speed-ups nextest A/B moves from 22:00 to 01:00 ("твой замер в 22 переносим на час ночи") | resume on the owner's command after midnight; A/B at 01:00 2026-12-02 | done (owner 2026-12-02: "Codex и OpenCode закончили свою работу, ты можешь продолжать"; F1088) | Q19 |
| Q21 | 2026-12-01 | Investigate the original race-camera shake | after the career and UI restoration | waiting (career and UI restoration) | row 140 |
| Q22 | 2026-12-01 | Consolidate the career/UI work into one working copy, then remove the redundant worktrees created for it ("сам пожалуйста удали лишние созданные тобой папки после слияния") | after merging into main and preserving test evidence | done (F1082) | docs/GARAGE_WORLD.md; docs/FRONT_END_FLOW.md; docs/RACE_HUD.md |
| Q23 | 2026-12-01 | Use research subagents proactively for independent source investigations on Career and UI | today, 2026-12-01 | in progress (three independent Results audits started; integrated source and builds remain in one worktree) | F1079 |
| Q24 | 2026-12-02 | Next playable release with the GOG desktop support of F1085 ("через пару дней нужно будет сделать новый релиз, когда закончим все текущие задачи") | after the current tasks finish (Q4, Q5, Q16/Q10, Shibuya probe, speed-ups) | waiting (current tasks) | F1085; tools/release_playable.ps1 |
| Q25 | 2026-12-02 | DiRT 1 (2007) study: track and car formats, whether a simple import works without substantial conversion, and whether the owner's `dirt-d3d9-sortmodes` DLL lets the game start on this PC ("реально ли сделать простой импорт трасс или автомобилей оттуда или нет ... проверить dll ... помогает ли он запустить игру") | now, after the Shibuya probe's build; the DLL launch after the speed-ups A/B | done (F1095, docs/DIRT1_STUDY.md: no simple import; the DLL plus the core-count edit makes the game playable here) | follows Q2 (F1043, F1045) |
| Q26 | 2026-12-02 | Release v0.2.0 of the owner's fork `PipeKnight/dirt-d3d9-sortmodes` (adds the GRID UTF-8 code page fix over upstream v0.1.0): push tag `v0.2.0` so its Actions workflow builds, attests and publishes ("может релиз там соберем?" / "Да, после проверки"). 2026-12-02: owner enabled Actions; VirusTotal step dropped on the owner's word ("VirusTotal убери"), README points at the fork (fork commit b90aa72) | after the Q25 DiRT 1 DLL test on this PC | done (2026-12-02: README gained the DiRT retail test, fork commit 3c0ab61; tag `v0.2.0` built, attested and published by Actions, https://github.com/PipeKnight/dirt-d3d9-sortmodes/releases/tag/v0.2.0, d3d9.dll SHA-256 `950b771d…`) | Q25; F1095 |
| Q27 | 2026-12-02 | Track and car imports from other Codemasters games: a drivable Dirt 3 tarmac import (F1096: about one to two weeks for a time trial on one route) and any DiRT 1 import (F1095); content only as a local owner-side overlay ("пока откладываем это сильно на будущее. Лучше уж сначала DLC и вырезанный контент подключим, а потом уже подобным займёмся") | after the official DLC and cut content are in (Q6, rows 137 and 138); far future, ask before starting | waiting (Q6: DLC and cut content) | row 163; Q18; Q25 |
| Q28 | 2026-12-02 | Release v0.3.0 of the owner's fork `PipeKnight/dirt-d3d9-sortmodes` with the `cpu_cores` option (DiRT's race-load crash without editing game files): merge branch `cpu-cores` into main and tag ("Да, выпускай") | after the F1097 DiRT and GRID runs | done (2026-12-02: main fast-forwarded to `53aaeed`, tag `v0.3.0` built, attested and published by Actions, https://github.com/PipeKnight/dirt-d3d9-sortmodes/releases/tag/v0.3.0, d3d9.dll SHA-256 `707e47e9…`) | Q26; F1097 |
| Q29 | 2026-12-02 | Leftover audit of every session and log entry ("Просканируй их на предмет недоделок! Это очень важно"): 42 lost agent items L01–L42 and 12 owner items O1–O12, tracked one by one in docs/LEFTOVER_AUDIT_2026-12-02.md | at once | in progress (bundles T, D, C, A dispatched 2026-12-02; P, S, G and L42 queued for free slots; O1 answered: Codex commits its worktree itself; O2–O12 asked) | docs/LEFTOVER_AUDIT_2026-12-02.md |
