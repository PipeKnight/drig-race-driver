# DRIG project log

The project's current state, open problems and next actions, plus an index of recent entries.
The entries themselves are one file each in [log/](log/INDEX.md): `log/F0532.md` holds F532.
Find details with `grep -rn "F512 " log/` or `grep -rln "Redgate" log/`; do not read all of log/.
Write new entries with `py -I tools/log_entry.py new "Title"` and run `check --fix` before every
push (AGENTS.md "Durable records"). Edit the state sections below only when a status changes.
Until 2026-10-21 (F532) the whole log was this one file; `git show d927d415:PROJECT_LOG.md` has it.

## Current state (2026-10-21, after F531)

Playable: `target/release/grid-app.exe` e57f2fd391e2 from source 6c8b4fad (origin/main a11cddf7 merged
locally), the portable copy and APKs a11cddf7de27 (F531). Work paused for several days (F531);
child sessions resume on the owner's word. Every "Not checked" below is open, not verified.

### Driving and physics
- Source-faithful single-car physics (suspension, tyres, steering, gearing, damage, deformation,
  body contacts, joints for tyre walls and armco) ported function by function and bit-checked against
  the original where captures exist; history in log/ F139–F300 and docs/VEHICLE_*.md, docs/CONTACT_*.md.
- Fixed 16 ms world step (owner decision F286; backlog row 11). The original steps once per frame by
  the frame time (F543); the interactive app runs at most 4 ticks per frame, so a slow tick slows the
  game instead of collapsing FPS (F544, docs/FRAME_STEPPING.md). Prop pieces sleep (F541) and park
  far from the player (F546); the tick's whole-world and row-buffer copies are gone (F546): a
  parked piece costs about 1.3 µs per tick, an awake one about 16 µs.
- F530: contacts with a normal drifted off unit length no longer pause the race.
- Open: backlog row 90, the player car thrown 450 m by a body contact at Le Mans tyre walls (tick
  30431 of the run8 repro, `local/handoff/robustness.md`); continuous collision covers only props and
  lost wheels (row 10); Porsche 911 weak solo (row 2).

### AI
- The original's AI driver is ported (line following, braking lines, traction control and ABS cap
  F444, Redgate brake-line ratio on the cruise tables and Derby avoid F476, reverse byte F517,
  catch-up config F439, drift AI).
- Open: first-corner losses with 12 cars (rows 30, 31: with the race manager the matrix loses 22,
  F662; Nürburgring 0 front row at a closing exit; the original's Nürburgring first corner matches
  the port); Washington route 0 no-brake bend has no 1:1 fix (row 41, F526).

### Events, career and race rules
- Modes: race on the 11 circuits of `route::CIRCUITS` (Donington, Nürburgring, Istanbul, Long Beach,
  Jarama, Yokohama, Spa, Milan, Shibuya, San Francisco F425, Circuit de la Sarthe F428) plus other routes
  such as Detroit and Washington (F520); time trial; drift (battle, GP, freestyle); touge incl. Haruna;
  Demolition Derby; Le Mans 24 Hours (race type 3, F429/F430). Circuit series F401/F457.
- Career (GRID World) screen with events, fields, payouts, head-to-heads, driver offers, eBay Motors,
  Flashback Bonus, Le Mans selection events and class positions (F424–F522).
- Original UI restoration (F1031): GRID World still uses the port's text-list layout. The original
  zone states, screen slots and garage camera/target messages are now mapped in
  [garage navigation](docs/GARAGE_WORLD.md#navigation-and-camera-dispatch-f1031). F1032 maps the
  camera cues, receivers and style blending for representative forward, reverse, smooth and
  overlay transitions. F1055 verifies cue attributes and nested timing on the shipped base
  and DLC events. The desktop Career host now builds the source-selected garage layout and
  uses the authored Main ↔ GRID World camera and glyph transitions
  (F1058). The child pages still use their existing layouts.
- The hosted loading facts panel now takes its key ranges, durations and easing from the original
  PSSG events (F1032); trigger side effects and load-estimate timing remain open.
- Hosted Career presents the shipped driver and team loading tables for ordinary own-team
  points events (F1069). Direct round advances show standings; garage entry and Resume show
  facts (F1136). Desktop regular grid races play the
  authored camera pan before the lights (F1065;
  one-window Donington Career PASS in F1074) and use
  Stats → replay → Results on a recorded finish (F1067).
  Saved head-cam bypasses the pan and keeps the full start-light lead-in
  (F1070). Conventional Career races now
  play the authored opening shot on the original grid/route camera basis
  (F1063), followed by the distance-driven
  dolly and a look at the front eligible opponent (F1066).
  The eye and target follow the track at their separately cued heights
  (F1061).
  The finish replay and the no-recording branch share the overlay clock
  (F1068). Generic desktop Results uses the original
  grid-relative world anchor (F1059). The integrated
  navigation, loading, start and finish window checks passed (F1075).
  The shared Results art now uses a fitted widescreen frame and only its bound title
  (F1077), verified at 1280×1024 in the Donington rear-grid comparison
  (F1082). Ordinary desktop Race Day
  and Career Results now share mode-specific buttons and replay availability;
  Career Exit preserves the unfinished round
  (F1083).
  Row labels/flags, the Continue hint, exact frame and lens, full
  speech-driven focus selection and special-event presentation remain open.
- Front end: Race Day, desktop career and launcher races use the one-window host (F1023/F1025/F1034,
  [front-end flow](docs/FRONT_END_FLOW.md#5-port-state-machine-authored)). Career collects the race
  result and resumes GRID World in the same window, using the shared loading screen.
- Career run 13 (Le Mans) rerun and paid as routine B (F1093). Drift GP and Freestyle Drift offer the seven drift
  cars (F783). Okutama loads (F663), and retirement and marshal flags are ported (rows 45–47 closed).

### Audio
- Engine (continuous mixer, gear shifts F528, every car's bank loads F519), tyres, collisions (F479),
  scrape (F488), glass (F511), landing and thumps (F502/F504), mix modes StartLine/Crashed/EndOfRace
  (F493/F496/F500). Spatial: listener as drawn (F1089), Car listener, reverb zones, stereo to 7.1
  panning, recorded check (F1092); optional HRTF headphone mode and the treble filter measured
  on the original backend (F1127); the 120-voice pool and impacts measured against the original
  (F1149); owner listening checklist open (AUDIO_RESEARCH §47).
- Open: gear clunk, backfire, whine and turbo (researched in F529, next for car-series,
  `local/handoff/car-series.md`); wind, crowd, beeps, speech, music (row 70); engine still sounds
  artificial to the owner (row 72); never compared by ear on this build.

### Graphics
- G426 verifies matched native aerial motion on opposite Donington turns, three-owner preparation, controlled Full smoke, and coherent native reset/fallback. Shibuya Reduced live preparation and Detroit ordinary history comparisons pass. A general antenna/fence compositor and owned optical coverage remain open.
- [Current graphics completion criteria](docs/GRAPHICS_ROADMAP_RU.md) cover DLAA detail, crowd, surface marks, delivery, original postprocessing and night lighting.
- G444 integrates nearest-pane motion, background coverage recovery and current aerial coverage with Full and Reduced smoke in native DLAA. Matched motion and fallback checks and the remaining contrast and performance questions are recorded in [Native DLAA](docs/NATIVE_DLAA.md).
- The [ordinary graphics reference acceptance](docs/ORDINARY_GRAPHICS_PARITY.md) records the owner's acceptance of F1164, its **56/59** numeric result, and the remaining Istanbul fence-background saturation, Jarama left-grandstand contrast and Jarama yellow-flag luma differences.
- The [racing material census](docs/GRAPHICS_AUDIT.md#coverage-of-the-enhanced--type2-default) spans all 92 installed racing routes: 42 shader groups and 6,635 named static vehicle placements. New native coverage priorities are water probe publication, moving and emissive scenery, architecture/glass LOD, foliage and shafts, and night road reflectors.
- The [cockpit-driver material change](log/F1182.md) restores the original body-lighting path in ordinary gameplay. Matched Lacetti/Le Mans and Supra/Jarama views retain the skinned driver and remove the pale sleeve and glove fill; the acceptance gate still passes the same **56/59** regions. Wheel-arch colour still needs material-owned image comparisons.
- The [combined vehicle finish change](log/F1198.md) restores authored tyre, rim, cold-disc, matte and metallic lighting in ordinary launcher graphics with the matching wheel and body-map sampler policies and low opponent diffuse banks. The rebased release verifies both window modes and the same **56/59** passing masks, including four recovered smoothed tread meshes at each registered venue. The initial integrated release also verifies the mixed BMW/Lacetti field.
- Six [vehicle finish programs](docs/TREAD_NORMAL_DETAIL.md#screen-space-mask-input-by-lighting-mode) consume projected-light RGB from the original's alternative NightLights mask; the CSM producer explicitly zeros these lanes. The vehicle overlay still needs the night term. The [wide head-cam roof probe](docs/COCKPIT.md#rear-body-in-the-wide-head-cam) isolates an orientation-sensitive shell strip above the rear side glass, separate from the large rear opening already fixed by F1240.
- Per-wheel brake heat drives positive disc emission. The owner selected a cap of **0.50** at 500 °C, recorded under [intentional differences](docs/FIDELITY_BACKLOG.md#intentional-differences-from-the-original). The matched Lacetti LOD1 replay verifies the stronger glow with Enhanced + Type2 and the same **56/59** registered masks. Exact native Lacetti chase coverage remains open.
- The installed Windows prototype and portable copy (`431ef74b`, EXE `3e2d606b5012`) default to Enhanced rendering with [source Type2 postprocessing](docs/ORIGINAL_POSTPROCESS.md), including track/camera/time-specific tint, bloom and vignette. Hosted normal and native DLAA windows and direct Supra/Jarama and Lacetti/Le Mans runs verify the default on the installed EXE. The original 59-region gate stays at **56/59**. Explicit Baseline comparisons and the mobile performance preset remain available.
- G412 connects live exterior lamp emission to each source physical damage cluster. Real asymmetric damage and ordinary intact controls pass. See [night lamps](docs/NIGHT_LIGHTS.md).
- G411 verifies native stock Lacetti antenna ownership in opaque and depth/motion. Purchased aerials include both zero and positive reflection responses. See [thin antenna](docs/ANTENNA_TEMPORAL.md).
- G410 restores authored normals on the nonreflective DXT5 infield family. The purchased loader and matched Washington runtime pass. See [track surface](docs/SKY.md).
- G417 restores Automatic smoke with F836 frame timing in ordinary MSAA4 and native DLAA. Both the repaired smoke passes and GPU cascade measurements were observed.
- G425 enables shared native DLAA base RGBA filtering on ordinary textured rigid car glazing. Matched Donington, active Shibuya smoke and camera/restart checks pass, including the observed material-pipeline fallback. Antenna doubling and fence flicker remain open.
- G415 verifies reversible native thin-geometry routing in a clear fixture. G416 measures Stock rear reflection. G418/G420 verify real thin-detail phase owners. G422 verifies shared-group refusal and an intact stock boundary. G419 verifies controlled Reduced overlap. G421/G423 witness ordinary Reduced routing and local color contribution. G424 verifies one clear moving aerial. Broader motion and exact fence ownership remain open. See [thin antenna](docs/ANTENNA_TEMPORAL.md).
- G408/G427 verify ordinary spectator movement, flashes and replay lifecycle. G427 restores the flash schedule after Flashback. See [crowd research](docs/CROWD_ANIMATION_RESEARCH.md).
- G407 restores the authored nonreflective track surface normal map in ordinary rendering, verified in forward, deferred and Native DLAA. See [track surface](docs/SKY.md).
- G406 fixes the source mesh coverage panic in deferred views by retaining its forward pass. Washington deferred and forward controls pass. See [static object materials](docs/STATIC_OBJECT_MATERIALS.md).
- G414 restores the tyre mark raw wheel-local point and pre-lift spacing, checked on grass, asphalt and Flashback.
- G398 and G400 restore travel-based skid seams and the original first quad/fade in live play and replay. Matched grass and mixed-field tests exercised both. See [Ground effects](docs/GROUND_EFFECTS_RESEARCH.md).
- G397 verifies cropped antenna coverage and the ordinary smoke tap. G403 verifies isolated Full smoke ordering on real shaft samples. Exact post-DLAA isolation and Reduced overlap remain open. See [thin antenna](docs/ANTENNA_TEMPORAL.md).
- G395 uses the source contact normal and surface-angle test for live and replay tyre marks. Matched native DLAA grass control has two fewer premature angular terminations, with the same contact gaps. Original visual comparison and strip cross-section remain open. See [Ground effects](docs/GROUND_EFFECTS_RESEARCH.md).
- G394 orders optional Type2 before SMAA and restores the source bloom exponent. G399 verifies the Le Mans effect with a fixed 16-car field. G401 orders Flashback Balance before SMAA. G428 records the original Shibuya frame. See [original postprocess](docs/ORIGINAL_POSTPROCESS.md).
- G393 adds source idle standing course officials in ordinary races. Matched Donington and Detroit captures show pose animation. G402 resets the shared flag producer on Race Restart. G404 adds authored flag roles, motion and rigid rods. Exact cloth and native cull phase remain open. See [crowd research](docs/CROWD_ANIMATION_RESEARCH.md).
- G392 restores each vehicle bank's source skid normal atlas and the two-UV signed basis. Donington native DLAA, mixed Detroit baseline and active BMW flashback checks passed. Direct original comparison for grass gaps is open. See [Ground effects](docs/GROUND_EFFECTS_RESEARCH.md).
- G390 follows the source timeline sun direction. G399 verifies direction and car beams in fixed-field Le Mans pairs and ordinary Haruna day/night checks. G405 connects ordinary exterior lamp materials to source route requests. See [Le Mans](docs/LE_MANS.md).
- G389 corrects sky motion in the shared prepass. Actual native DLAA p99 reprojection error drops from 1.311 to 0.015 px in the audited background ROI. Production Win release and camera/restart checks passed; the separate antenna trail remains open. See [Native DLAA](docs/NATIVE_DLAA.md).
- G388 (main cf8c3b15/PR44) adds source walkers and moving marshals to ordinary races. Matched Milan/Yokohama captures, restart/replay lifecycle, 1,776 tests, four unchanged identities and 24 quick soaks passed. Source audio, camera flashes and near standing crowds are on main. Exact native cull re-entry timing and flag officials remain open.
- G384/G385 (main PR41/PR42) cover per-vehicle mark banks and replay continuity, source-driven night intensity, and the optional Type2 postprocess. Native colour-transfer confirmation and the Shibuya exposure mismatch remain open. The 4x and external-motion DLAA trials did not fix the antenna trail.
- G310–G376 (27 October to 1 November 2026: crowd, lamps, headlights, DLAA, skid marks, smoke, glass, static-object coverage) moved to [docs/GRAPHICS_STATE_HISTORY.md](docs/GRAPHICS_STATE_HISTORY.md) in L07 (Fnew-bundle-t-tooling-and-process-fix-5ea2-and-process-fix-5ea2).
- Graphics records: log/G*.md and docs/GRAPHICS_ROADMAP_RU.md; optional graphics builds remain separate from the general playable. Every circuit draws its own sky and layered road (F515, docs/SKY.md).
- F776/F781 (in main) render street and vehicle lights from route and car data and apply the baseline
  night level and Le Mans timeline lighting. G384 resumes enhanced time-of-day and its verification.
- Open: the original post-process chain (row 77), the enhanced
  profile only for Lacetti on Donington (row 78), strobing wheels (row 81).
- Earlier foundations are indexed in G379–G383 for DLAA hints, crowd readers, lamp ownership and source lighting.

### Android and platforms
- [v0.1.2](https://github.com/PipeKnight/drig-race-driver/releases/tag/v0.1.2) is the Latest public release (2026-12-04, F1143). The Android importer accepts the supported GOG build, and the complete 1,957-file import passed desktop JVM tests with the original Steam and GOG data.
- Desktop (#93): Steam remains the default when both installs are present; Windows can find the registered GOG build. The shared physics parameter reader derives identical BP01, DF01 and CD01 from either executable; see [settings](docs/SETTINGS.md#4-bp01-df01-and-cd01-from-the-users-gridexe).
- v0.1.0 published 2026-11-24 (F909): GitHub Latest release, tag on 1ed1b050; Windows exe, Linux tar.gz and AppImage; the macOS DMG follows.
  Windows player build F906: one exe without the `dev-tools` feature, portable
  `DRIG-data` beside the exe, player flags (`--help`, docs/SETTINGS.md section 6), exe, notices .txt and SHA256SUMS (no zip) from
  `tools/package_desktop.ps1`. In-app update (row 131, docs/UPDATES.md): ask-first daily check of the GitHub releases, verified download, swap with health check and rollback (Windows exe, Linux AppImage); untested across two real releases, no minisign key yet. The player start opens the main menu (GRID World, Race Day, Exit; F1104); every front-end window follows the window preferences (row 147 closed, F1105). Open: developer flags still parse, single Android APK.
- macOS F577: native arm64 release build and code-only `DRIG.app` packaging pass
  on macOS 15.7.7, with no engine changes. CLI help and the menu's expected
  missing-installation exit pass; Finder launch, graphics, input, audio and
  actual races are not tested (no game data). See [docs/MACOS.md](docs/MACOS.md).
- Android P9–P12: code-only APK importing the user's own GRID folder (F405), bundled event APKs
  (F418), touch/tilt/pad controls (P11, F404), per-system profiling (F395); docs/ANDROID.md.
- Open: lean default 33–38 FPS on a cool phone, throttled after 2 min to about 25 (cap 30: 28.6, 1.2 % frames ≥50 ms), dips are heavy views rounded to 50 ms (F933);
  MIUI votes the app to 60 Hz above its setFrameRate hint, only the phone's settings lift it; no sustained mode or Game Mode on MIUI (F933); Game Turbo game-list membership adds about 3.4 heavy GPU ms and ADPF opens no session (F948);
  pad rumble and phone vibration are not felt on the phone yet (row 22); the dent cost on the phone is unmeasured (L27);
  `check_visibility` and light visibility run every frame (PERFORMANCE.md); the PostUpdate holder is unnamed (F891) and about 11 ms per frame of Render/PostUpdate exclusive time is outside any system span (F912).
- Phone proxy (F919): `tools/phone_proxy.ps1 -Rev A -Compare B` predicts the Xiaomi frame delta from a
  desktop run in about 8 minutes (noise about 2 ms with 3 runs); scene-work gains are an upper bound.

### Tooling and process
- Build gate `tools/build_gate.ps1` and nightly soak (F524); shared seed build and rust-lld (F467);
  `tools/prune_build_dirs.ps1` (F438); grid-soak harness (docs/SOAK_TESTING.md); check levels and the
  identity check in docs/TOOLCHAIN.md.
- F913: GitHub Actions CI without game data (docs/TOOLCHAIN.md, "Continuous integration").
- F532: the log is split into log/ with `tools/log_entry.py`; open capture work is listed in
  [docs/CAPTURE_BACKLOG.md](docs/CAPTURE_BACKLOG.md).

## Open problems

The full list is [docs/FIDELITY_BACKLOG.md](docs/FIDELITY_BACKLOG.md) (rows 1–90; "Top 10 by gameplay
impact" at its head). The most visible now:
1. AI first-corner pile-ups (rows 30, 31).
2. Missing sounds and the artificial engine (rows 70–72).
3. Force feedback, wheel input and pad rumble on Windows (F602), pad and phone vibration on Android (F604) need the owner's wheel test (row 22).
4. Le Mans body-contact blow-up (row 90).
5. Drift Battle stand-in cars and low AI drift scores (rows 36, 52).
Work that needs a live recording of the original grid.exe: [docs/CAPTURE_BACKLOG.md](docs/CAPTURE_BACKLOG.md).

## Next actions

Owner-approved, deferred and waiting work is listed in [docs/OWNER_QUEUE.md](docs/OWNER_QUEUE.md);
`py -I tools/owner_queue.py` prints it with the open owner rows of the backlog (F1042). Startable now
(2026-12-01): spatial audio, rows 154 and 142 (Q4); distribution follow-ups of Q5 (owner checks listed there); the career
event 13 rerun (Q10); the HUD stats slide-in, row 162 (Q16).

## Where to look

- Every document by subsystem: [docs/INDEX.md](docs/INDEX.md); every tool by purpose:
  [tools/README.md](tools/README.md).
- Plans: [docs/IMPLEMENTATION_PLAN.md](docs/IMPLEMENTATION_PLAN.md),
  [docs/NEXT_MILESTONES.md](docs/NEXT_MILESTONES.md) (14 October, partly historical).
- Builds and checks: [docs/TOOLCHAIN.md](docs/TOOLCHAIN.md), [docs/PROTOTYPE_BUILD_UPDATES.md](docs/PROTOTYPE_BUILD_UPDATES.md),
  [docs/TRY_THE_PROTOTYPE.md](docs/TRY_THE_PROTOTYPE.md), [docs/DISK_USAGE.md](docs/DISK_USAGE.md).
- Areas: [docs/AI_DRIVER_PORT.md](docs/AI_DRIVER_PORT.md), [docs/AUDIO_RESEARCH.md](docs/AUDIO_RESEARCH.md),
  [docs/CAREER_RESEARCH.md](docs/CAREER_RESEARCH.md), [docs/DISCIPLINES.md](docs/DISCIPLINES.md),
  [docs/SERIES.md](docs/SERIES.md), [docs/ANDROID.md](docs/ANDROID.md), [docs/GRAPHICS_INTEGRATION.md](docs/GRAPHICS_INTEGRATION.md),
  [docs/ROBUSTNESS_RESEARCH.md](docs/ROBUSTNESS_RESEARCH.md), [docs/RUNTIME_LIMITS_AUDIT.md](docs/RUNTIME_LIMITS_AUDIT.md).
- Original installation and evidence rules: AGENTS.md; legacy 6–9 October layout (objective, F001–F095
  findings table, hypotheses, document map): [log/legacy/](log/INDEX.md#legacy-sections-69-october-2026-layout).

## Recent entries

<!-- log-index:start (generated by tools/log_entry.py; do not edit by hand) -->

| Entry | Date | Title |
|---|---|---|
| [F1261](log/F1261.md) | 2026-12-10 | Identify the native Day and Type2 stores in the traced Lacetti frame |
| [F1260](log/F1260.md) | 2026-12-10 | Trace the original Lacetti on the Mulsanne Straight |
| [F1259](log/F1259.md) | 2026-12-10 | Cold Codex archive: restore test and apitrace parts in HSE |
| [F1258](log/F1258.md) | 2026-12-10 | Reuse the authored garage camera in Race Day |
| [F1257](log/F1257.md) | 2026-12-10 | Drive the original Lacetti to 263 km/h on the Mulsanne Straight |
| [F1256](log/F1256.md) | 2026-12-10 | Measure the original Le Mans Lacetti launch at 165 Hz |
| [F1255](log/F1255.md) | 2026-12-10 | Identify the exterior cabin section behind cockpit pillar glare |
| [F1254](log/F1254.md) | 2026-12-10 | Preflight native Lacetti Le Mans motion capture |
| [F1253](log/F1253.md) | 2026-12-10 | Trace vehicle mask channels and cockpit roof coverage |
| [F1252](log/F1252.md) | 2026-12-09 | Catch-up race distance on the progress track; paced drift comparison |
| [F1251](log/F1251.md) | 2026-12-09 | L32 wedged drift recovery against the original |
| [F1250](log/F1250.md) | 2026-12-09 | L30 Milan start and bend against the original |
| [F1249](log/F1249.md) | 2026-12-10 | Enhanced lamp, window and cabin optics read one shared timeline light |
| [F1248](log/F1248.md) | 2026-12-09 | Preserve interpolated normals in authored vehicle lighting |
| [F1247](log/F1247.md) | 2026-12-10 | Archive cold Codex local evidence to HSE |
| [F1246](log/F1246.md) | 2026-12-10 | Locate original Race Day menu art and transitions |
| [F1245](log/F1245.md) | 2026-12-09 | Share Driver Assists controls for the Race Day setup |
| [F1244](log/F1244.md) | 2026-12-09 | Build lock night slots |
| [F1243](log/F1243.md) | 2026-12-09 | Le Mans 24: car finish overlays keep their bounds and read one shared timeline light |
| [F1242](log/F1242.md) | 2026-12-09 | Return from Race Day options before starting |
| [F1241](log/F1241.md) | 2026-12-09 | Prioritize complete Race Day presentation before Career |
| [F1240](log/F1240.md) | 2026-12-09 | Audit racing material coverage and restore the rear cockpit shell |
| [F1239](log/F1239.md) | 2026-12-09 | Trace animated sign atlas and projected scenery inputs |
| [F1238](log/F1238.md) | 2026-12-09 | L32: Drift Battle tooling runs the original's drift field; live drift capture of the original |
| [F1237](log/F1237.md) | 2026-12-09 | L30: inter-car slipstream (car manager 0x9B2330) ported |
| [F1236](log/F1236.md) | 2026-12-09 | AI-driven player slot uses the AI's aids |
| [F1235](log/F1235.md) | 2026-12-09 | Install and verify Enhanced Type2 desktop playable |
| [F1234](log/F1234.md) | 2026-12-09 | Le Mans 24: track surfaces, raw scenery and far cars read the timeline light from shared buffers |
| [F1233](log/F1233.md) | 2026-12-09 | Use Enhanced and Type2 for ordinary desktop races |
| [F1232](log/F1232.md) | 2026-12-09 | Set the chosen hot brake-disc glow cap |
| [F1231](log/F1231.md) | 2026-12-09 | Queue realistic temperature-dependent tyre grip |
| [F1230](log/F1230.md) | 2026-12-09 | Check tyre warm-up by race mode and record brake fade request |
| [F1229](log/F1229.md) | 2026-12-09 | Verify native Event History on whole-event retirement |
| [F1228](log/F1228.md) | 2026-12-09 | Trace the original tyre warm-up index and grip switch |
| [F1227](log/F1227.md) | 2026-12-09 | Cockpit glass slots |
| [F1226](log/F1226.md) | 2026-12-09 | Keep unrelated render fixtures independent of native DLAA |
| [F1225](log/F1225.md) | 2026-12-09 | Drift-soak retirements: the struck bodies named (L32) |
| [F1224](log/F1224.md) | 2026-12-09 | Autopilot and reference cars get the AI grip inputs (L30) |
| [F1223](log/F1223.md) | 2026-12-08 | Cockpit mirror glass follows its wing mirror |
| [F1222](log/F1222.md) | 2026-12-08 | Enable source race postprocessing by default |
| [F1221](log/F1221.md) | 2026-12-08 | AI track view reseeks only on events, like the original (L37) |
| [F1220](log/F1220.md) | 2026-12-08 | A panel pinned against a stopped car stops being turned (L36) |
| [F1219](log/F1219.md) | 2026-12-08 | Two drift-soak retirements examined (L32) |
| [F1218](log/F1218.md) | 2026-12-08 | traffic-jarama and donington-race scenarios get automated checks (L33) |
| [F1217](log/F1217.md) | 2026-12-08 | The Washington Viper wrecks are pack cars entering flat kinks off line (L30) |
| [F1216](log/F1216.md) | 2026-12-08 | The original clamps a long frame at 0.08 s and steps physics at most twice (L38) |
| [F1215](log/F1215.md) | 2026-12-08 | Freestyle layout soaks without AI waypoints (L31) |
| [F1214](log/F1214.md) | 2026-12-08 | Donington chaos-prop pool errors are gone since F697 (L34) |
| [F1213](log/F1213.md) | 2026-12-08 | Basic entities never break in the original (L35) |
| [F1212](log/F1212.md) | 2026-12-08 | RecompLauncher publish list of the 23 emitted achievements |
| [F1211](log/F1211.md) | 2026-12-08 | HRTF listening test: gain, DC, limiter, InCar camera filter and the voice log |
| [F1210](log/F1210.md) | 2026-12-08 | Ornament fade levels keep their spawn bounds |
| [F1209](log/F1209.md) | 2026-12-08 | Frame-split smoke accepts a logged retirement as the end |
| [F1208](log/F1208.md) | 2026-12-08 | L39 trees in reflections |
| [F1207](log/F1207.md) | 2026-12-08 | Race-side achievements |
| [F1206](log/F1206.md) | 2026-12-08 | Drive brake-disc emission from per-wheel temperature |
| [F1205](log/F1205.md) | 2026-12-08 | Spatial audio: label the Shift cockpit recipe as an unsourced AI-generated hypothesis |
| [F1204](log/F1204.md) | 2026-12-08 | Spatial audio third pass: GT7 primary slides, MagLS, near-field HRTF, Shift FMOD, Codemasters recording |
| [F1203](log/F1203.md) | 2026-12-08 | Backlog row 180: optional Shift-style crash and speed blur |
| [F1202](log/F1202.md) | 2026-12-08 | Spatial audio: NFS Shift cockpit recipe assessed against sources and the original |

Older entries: [log/INDEX.md](log/INDEX.md).

<!-- log-index:end -->
