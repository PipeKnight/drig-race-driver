# DRIG project log

The project's current state, open problems and next actions, plus an index of recent entries.
The entries themselves are one file each in [log/](log/INDEX.md): `log/F0532.md` holds F532.
Find details with `grep -rn "F512 " log/` or `grep -rln "Redgate" log/`; do not read all of log/.
Write new entries with `py -I tools/log_entry.py new "Title"` and run `check --fix` before every
push (AGENTS.md "Durable records"). Edit the state sections below only when a status changes.
Until 2026-10-21 (F532) the whole log was this one file; `git show d927d415:PROJECT_LOG.md` has it.

## Current state (2026-10-21, after F531)

Playable: `target/release/grid-app.exe` in the main checkout. The newest log entry titled
"Playable version of ..." names its source, SHA-256 and checks. Every "Not checked" below is open, not verified.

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
  lost wheels (row 10).

### AI
- The original's AI driver is ported (line following, braking lines, traction control and ABS cap
  F444, Redgate brake-line ratio on the cruise tables and Derby avoid F476, reverse byte F517,
  catch-up config F439, drift AI).
- AI cars steer unassisted, as in the original
  ([F1696](log/F1696.md)):
  that closed the first-corner losses and the weak Porsche 911 (rows 2, 30, 31).
- Open: how many cars a full field loses on San Francisco and Spa, and whether the scripted driver
  mistakes are as severe in the original (row 554); Istanbul turn 8 pace (row 41).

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
  Distance Raced reads accepted laps from saved race progress. Native save deltas
  after a completed lap and a point-to-point run still need confirmation.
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
- [Wet roads](docs/ROAD_MATERIAL_RESPONSE.md#matched-receivers-and-marker-lights): asphalt and [translated markings](docs/ROAD_MATERIAL_RESPONSE.md#marking-coverage-without-moving-the-camera) read one live map. The joint marking and reflection mip changes lower edge MAE 13.71 → 1.63. [Fixed reflectors](docs/STATIC_OBJECT_MATERIALS.md#fixed-reflectors-in-the-main-view) lower sign error 67.16 → 5.23, preserving 56/59. The global UV change fails Le Mans and is excluded. [Separate ground depth](docs/ROAD_MATERIAL_RESPONSE.md#sunlit-asphalt-and-the-near-shadow-map) remains a replay experiment.
- The [racing material census](docs/GRAPHICS_AUDIT.md#coverage-of-the-enhanced--type2-default) spans all 92 installed racing routes: 42 shader groups and 6,635 named static vehicle placements. New native coverage priorities are water probe publication, moving and emissive scenery, architecture/glass LOD, foliage and shafts, and night road reflectors.
- The [cockpit-driver material change](log/F1182.md) restores the original body-lighting path in ordinary gameplay. Matched Lacetti/Le Mans and Supra/Jarama views retain the skinned driver and remove the pale sleeve and glove fill; the acceptance gate still passes the same **56/59** regions. Wheel-arch colour still needs material-owned image comparisons.
- The [combined vehicle finish change](log/F1198.md) restores authored tyre, rim, cold-disc, matte and metallic lighting in ordinary launcher graphics with the matching wheel and body-map sampler policies and low opponent diffuse banks. The rebased release verifies both window modes and the same **56/59** passing masks, including four recovered smoothed tread meshes at each registered venue. The initial integrated release also verifies the mixed BMW/Lacetti field.
- Six [vehicle finish programs](docs/TREAD_NORMAL_DETAIL.md#screen-space-mask-input-by-lighting-mode) consume projected-light RGB. [F1336](log/F1336.md) added the night term to authored finishes. The two LOD checks establish port-side response; a matched original night render is still open. [Wheel coverage and motion](docs/TREAD_NORMAL_DETAIL.md#wheel-coverage-and-motion-at-260957-kmh) separate the moving reference from the stationary render. [Matched wide head-cam replays](docs/COCKPIT.md#rear-body-in-the-wide-head-cam) trace the front strip to exterior Cabin overlap and the rear strip to bright direct light on both the retained shell and an authored interior surface. Both strips remain open; the large rear opening was fixed by F1240.
- [Placed shaft phase and fade](log/F1297.md) and [reflective road normal maps](log/F1299.md) pass the same **56/59** reference regions. The [planar visibility query](docs/ROAD_MATERIAL_RESPONSE.md#planar-visibility-query) accounts for 51/51 joined rigid draws and 16/16 static instances on the CPU. [Wheel dirt measurements](log/F1300.md) isolate a sidewall error reduction and an independent rim residual; the [authored windscreen dust bindings](log/F1302.md) are traced across the installed variants.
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
- [v0.1.3](https://github.com/PipeKnight/drig-race-driver/releases/tag/v0.1.3) is the Latest public release (2026-12-15, F1470): Windows exe and zip, Linux AppImage and tar.gz and the macOS DMG from release-packages CI, and the signed Android APK. Its player notes are the "Changes in v0.1.3" section of docs/PLAYER_README.md.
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
  pad rumble and phone vibration are not felt on the phone yet (row 22); dents cost nothing steady but opponents' dents spike to 17–32 ms in one frame (F1374); the bundled profile APK of 4f0f9559 (2026-12-11) measures about 50 GPU ms and 18–25 FPS against 22 ms and 32 FPS on 1a741c53 (2026-11-25), `g_transp` 32 against 1.4 ms: explained by the crowd edge pass replaying the scene, which the mobile preset now skips; about 5 ms of the Type2 grade remain (F1389, docs/ANDROID_GPU.md section 11; ranked leads in [docs/ANDROID_OPTIMIZATION_LEADS.md](docs/ANDROID_OPTIMIZATION_LEADS.md));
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
1. Rivals lost in a full field on San Francisco and Spa (row 554).
2. Missing sounds (rows 70, 71).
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
| [F2012](log/F2012.md) | 2026-12-28 | Race titles and the introduced car's panel stand in the intro |
| [F2011](log/F2011.md) | 2026-12-28 | Derby starts: five recordings lie within the port's spread, row 584 closed |
| [F2010](log/F2010.md) | 2026-12-28 | Rivals free themselves from jams as fast as the original's |
| [F2009](log/F2009.md) | 2026-12-29 | The car keeps its own shadow in every view but the bumper one, as the original; the day freezes come mostly with raw and crowd drawn |
| [F2008](log/F2008.md) | 2026-12-28 | A gate names programs that Windows could not start |
| [F2007](log/F2007.md) | 2026-12-28 | Row 903: the scenery cutouts' private target is not the cause of the day freezes; the freezes follow one half of the scene |
| [F2006](log/F2006.md) | 2026-12-28 | A lost part no longer takes the car's shadow with it |
| [F2005](log/F2005.md) | 2026-12-28 | The push gate looks for Windows-only code function by function |
| [F2004](log/F2004.md) | 2026-12-28 | The preview build of March 2008 compared with the final game |
| [F2003](log/F2003.md) | 2026-12-28 | The minimap's brake light works for the V8 cars |
| [F2002](log/F2002.md) | 2026-12-28 | Dev server dashboard lists other queues of the same machine |
| [F2001](log/F2001.md) | 2026-12-28 | The owner takes the original's two contact rules for rivals; the mass set of each kind of event |
| [F2000](log/F2000.md) | 2026-12-28 | The name tag of the nearer car covers the others |
| [F1999](log/F1999.md) | 2026-12-28 | Friction in the hinge keeps every loose boot lid calm |
| [F1998](log/F1998.md) | 2026-12-28 | The race numbers' digits were missing on every phone; a test compares the import list with the sources |
| [F1997](log/F1997.md) | 2026-12-28 | A hard crash destroys the engine and ends the car's race |
| [F1996](log/F1996.md) | 2026-12-28 | One driver offer opens below its board, with its event and its car |
| [F1995](log/F1995.md) | 2026-12-28 | The Team Mate page in the original's artwork |
| [F1994](log/F1994.md) | 2026-12-28 | The packs' online events are championships of the career |
| [F1993](log/F1993.md) | 2026-12-28 | Windows functions shared by several modules are declared once |
| [F1992](log/F1992.md) | 2026-12-28 | Archive the cold soak, playtest and phone logs of local/ to the HSE cloud |
| [F1991](log/F1991.md) | 2026-12-28 | The push gate fails on compiler warnings, and runs one large compiler at a time when memory is short |
| [F1990](log/F1990.md) | 2026-12-28 | The start watch on Windows: dumps, second attempt and the first loops |
| [F1989](log/F1989.md) | 2026-12-28 | A start that hangs ends after a deadline, and graphics devices are made one at a time |
| [F1988](log/F1988.md) | 2026-12-27 | Lamp clusters keep their spheres and visibility changes are found by whole columns: patched bevy_light and bevy_camera |
| [F1987](log/F1987.md) | 2026-12-28 | The drift meter shows only in the bumper and bonnet views, as in the original |
| [F1986](log/F1986.md) | 2026-12-28 | Rows 903 and 669: the day freezes were not seen with an empty scene; no blinking car shadow on film |
| [F1985](log/F1985.md) | 2026-12-28 | Name tags over the cars of the team that a driver offer asks to beat |
| [F1984](log/F1984.md) | 2026-12-28 | Playable version of 28 December, 8160d54ca |
| [F1983](log/F1983.md) | 2026-12-27 | A new licence opens its box on the career podium |
| [F1982](log/F1982.md) | 2026-12-28 | Every car wears its race number |
| [F1981](log/F1981.md) | 2026-12-28 | Bathurst has its map in the menu, and the original also falls back to default AI data |
| [F1980](log/F1980.md) | 2026-12-28 | Garages are drawn at twice the size up to 1080 rows |
| [F1979](log/F1979.md) | 2026-12-27 | A loose boot lid balances at its hinge and no longer trembles |
| [F1978](log/F1978.md) | 2026-12-27 | The 911's rear wheel stands where the original's does; the test camera was too high |
| [F1977](log/F1977.md) | 2026-12-28 | Row 902: the phone also finishes its prepass while the main draws are recorded, 5% more FPS |
| [F1976](log/F1976.md) | 2026-12-28 | The original's rivals are light and mostly rigid |
| [F1975](log/F1975.md) | 2026-12-28 | How often and in how many bits the original sends a car |
| [F1974](log/F1974.md) | 2026-12-27 | Driver Offers stands in the garage as the original's boards |
| [F1973](log/F1973.md) | 2026-12-28 | Rows 903 and 904: rare day freezes counted in turn, and the tree card shaders on a desktop card |
| [F1972](log/F1972.md) | 2026-12-27 | Phone freezes: the one-call tree card shader hangs the Adreno 740; only Mali keeps it |
| [F1971](log/F1971.md) | 2026-12-27 | The main view's commands are finished in two parts on Linux too |
| [F1970](log/F1970.md) | 2026-12-27 | The two V8 Supercars race: a series of their own from the player's pack |
| [F1969](log/F1969.md) | 2026-12-27 | Playable version of 27 December, 209c429ef |
| [F1968](log/F1968.md) | 2026-12-27 | The water fades into the haze and mirrors the bright sky, as in the original |
| [F1967](log/F1967.md) | 2026-12-27 | Cars lean as little as in the original |
| [F1966](log/F1966.md) | 2026-12-27 | San Francisco recordings hold four car models: rows 658 and 827 corrected |
| [F1965](log/F1965.md) | 2026-12-27 | Every fixed prop keeps its own contacts with a car or a loose piece |
| [F1964](log/F1964.md) | 2026-12-27 | wgpu-core keeps pass command vectors, encoder trackers and the submit scope between uses |
| [F1963](log/F1963.md) | 2026-12-27 | Engine, exhaust, gearbox and cockpit sound from their own places |
| [F1962](log/F1962.md) | 2026-12-27 | The crowd pass timed on the owner's graphics card |
| [F1961](log/F1961.md) | 2026-12-27 | My Team and the rankings stand in the garage as the original's |
| [F1960](log/F1960.md) | 2026-12-27 | Memory in a long race levels off after ten minutes; names of shadow passes are freed |
| [F1959](log/F1959.md) | 2026-12-27 | Garage people no longer jump between two clips |
| [F1958](log/F1958.md) | 2026-12-27 | Rivals reach the San Francisco walls as often as in the original and lose less speed there |
| [F1957](log/F1957.md) | 2026-12-27 | The recorded San Francisco races had four car models, not twelve Skylines |
| [F1956](log/F1956.md) | 2026-12-27 | Dev server dashboard: a status page for any Linux machine |
| [F1955](log/F1955.md) | 2026-12-27 | Extra content: the Porsche 911 GT3 is on sale, the packs' 18 cars and Bathurst can be raced |
| [F1954](log/F1954.md) | 2026-12-27 | How the original predicts a remote car between messages |
| [F1953](log/F1953.md) | 2026-12-27 | Owner decisions of 27 December: online, V8 cars, same result everywhere |

Older entries: [log/INDEX.md](log/INDEX.md).

<!-- log-index:end -->
