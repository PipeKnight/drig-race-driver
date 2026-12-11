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
- Six [vehicle finish programs](docs/TREAD_NORMAL_DETAIL.md#screen-space-mask-input-by-lighting-mode) consume projected-light RGB from the original's alternative NightLights mask. The vehicle overlay still needs the night term. [Matched wide head-cam replays](docs/COCKPIT.md#rear-body-in-the-wide-head-cam) trace the front strip to exterior Cabin overlap and the rear strip to bright direct light on both the retained shell and an authored interior surface. Both strips remain open; the large rear opening was fixed by F1240.
- [Placed shaft phase and fade](log/F1297.md) and [reflective road normal maps](log/F1299.md) pass the same **56/59** reference regions. The shared dynamic road reflection map and reflective marking receivers are still open. [Wheel dirt measurements](log/F1300.md) isolate a sidewall error reduction and an independent rim residual; the [authored windscreen dust bindings](log/F1302.md) are traced across the installed variants.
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
| [F1344](log/F1344.md) | 2026-12-10 | Row 95: sounds stop when a wreck or retire freezes the race |
| [F1343](log/F1343.md) | 2026-12-10 | Row 167: gear whine plays the sample its preset entry names |
| [F1342](log/F1342.md) | 2026-12-10 | Row 177: spatial check judges HRTF sides on the high band |
| [F1341](log/F1341.md) | 2026-12-10 | Discipline and race-HUD rows 48 54 57 58 59 68 162: static RE and ports |
| [F1340](log/F1340.md) | 2026-12-11 | Trace the native Jarama failure after late menu attach |
| [F1339](log/F1339.md) | 2026-12-11 | Record exterior glass A/B and the uninstrumented cloth startup |
| [F1338](log/F1338.md) | 2026-12-11 | Retry geometric cockpit ownership and verify the glass daylight gate |
| [F1337](log/F1337.md) | 2026-12-11 | Qualify the unpatched cloth gate observer through suspended arming |
| [F1336](log/F1336.md) | 2026-12-10 | Restore the NightLights mask response on authored vehicle finishes |
| [F1335](log/F1335.md) | 2026-12-11 | Reach the native cloth actor and gate without early inline hooks |
| [F1334](log/F1334.md) | 2026-12-11 | Resolve the planar vehicle shader variants and authored fade bounds |
| [F1333](log/F1333.md) | 2026-12-11 | Rehearse vehicle graphics after the scene module split |
| [F1332](log/F1332.md) | 2026-12-10 | Split grid-app main.rs, batch 2 |
| [F1331](log/F1331.md) | 2026-12-11 | Measure asymmetric live brake display weights |
| [F1330](log/F1330.md) | 2026-12-11 | Isolate the Jarama publisher and view probes |
| [F1329](log/F1329.md) | 2026-12-11 | Identify native Shibuya planar vehicle sections |
| [F1328](log/F1328.md) | 2026-12-11 | Verify native Shibuya screen AO fade publication |
| [F1327](log/F1327.md) | 2026-12-11 | Verify wind call and return without patching native instructions |
| [F1326](log/F1326.md) | 2026-12-11 | Localize the native cloth observer failure to wind publication |
| [F1325](log/F1325.md) | 2026-12-11 | Verify both native index-buffer write witnesses in the cloth collector |
| [F1324](log/F1324.md) | 2026-12-11 | Record the armed Jarama cloth observer access violation |
| [F1323](log/F1323.md) | 2026-12-11 | Match native exterior glass dust uploads to the high general texture bank |
| [F1322](log/F1322.md) | 2026-12-11 | Improve the moving Lacetti fixture against the retained colour pose |
| [F1321](log/F1321.md) | 2026-12-10 | Accumulate vehicle dirt from live wheel contacts |
| [F1320](log/F1320.md) | 2026-12-11 | Recover the shared scenery ripple wind publisher |
| [F1319](log/F1319.md) | 2026-12-11 | Resolve the projected scenery colour and reflection pass split |
| [F1318](log/F1318.md) | 2026-12-11 | Record authored cockpit pane sampling controls and wheel operand replay |
| [F1317](log/F1317.md) | 2026-12-11 | Verify live exterior glass dust sampling in the retained Lacetti trace |
| [F1316](log/F1316.md) | 2026-12-11 | Qualify authored cockpit windscreen source inputs |
| [F1315](log/F1315.md) | 2026-12-10 | Build lock: queue cleanup race killed waiters |
| [F1314](log/F1314.md) | 2026-12-10 | Identify the exterior glass dust texture binding |
| [F1313](log/F1313.md) | 2026-12-10 | Identify shell and glazing owners of the held cockpit shadow taps |
| [F1312](log/F1312.md) | 2026-12-10 | Test the native cockpit shadow settings against the held roof leak |
| [F1311](log/F1311.md) | 2026-12-10 | Measure wheel colour on registered triangle cohorts |
| [F1310](log/F1310.md) | 2026-12-10 | Register native and port wheel samples by triangle |
| [F1309](log/F1309.md) | 2026-12-10 | Protect the desktop during full Jarama capture |
| [F1308](log/F1308.md) | 2026-12-10 | Verify one-process Jarama dispatch after race confirmation |
| [F1307](log/F1307.md) | 2026-12-10 | Verify the windscreen dust payloads and opacity equation |
| [F1306](log/F1306.md) | 2026-12-10 | Identify the car shadow bias crossing the cockpit roof |
| [F1305](log/F1305.md) | 2026-12-10 | Join cockpit Day depth and exposed wheel shader operands |
| [F1304](log/F1304.md) | 2026-12-10 | Use signed visibility planes for vehicle reflections |
| [F1303](log/F1303.md) | 2026-12-10 | Verify a matched LOD0 response to native wheel dirt |
| [F1302](log/F1302.md) | 2026-12-10 | Trace the native cockpit windscreen dirt inputs |
| [F1301](log/F1301.md) | 2026-12-10 | Three-day sprint plan and build-lock rule for non-compile jobs |
| [F1300](log/F1300.md) | 2026-12-10 | Measure the trace05 wheel dirt response through Type2 |
| [F1299](log/F1299.md) | 2026-12-10 | Restore authored normal maps for reflective road surfaces |
| [F1298](log/F1298.md) | 2026-12-10 | Le Mans 24 drive_tick: fewer pool tasks do not help |
| [F1297](log/F1297.md) | 2026-12-09 | Restore the placed light shaft phase and fade |
| [F1296](log/F1296.md) | 2026-12-10 | Recover the original tyre warm-up observations from retained runs |
| [F1295](log/F1295.md) | 2026-12-10 | Identify the head-cam colour writers and sample the native dispatch gate |
| [F1294](log/F1294.md) | 2026-12-10 | Delete the D:\backup copies of the HSE evidence ZIPs |
| [F1293](log/F1293.md) | 2026-12-10 | AI line: the Yokohama route_7 drift remainder is vehicle force at large slip |
| [F1292](log/F1292.md) | 2026-12-10 | Fix the renumbered AI overtaking and class-key references |
| [F1291](log/F1291.md) | 2026-12-10 | AI class brake lines keyed by the config class (drift cars on the lines' own data) |
| [F1290](log/F1290.md) | 2026-12-10 | Locate stock Race Day livery labels |
| [F1289](log/F1289.md) | 2026-12-10 | Restore exact inputs for the queued graphics checks |
| [F1288](log/F1288.md) | 2026-12-10 | Trace visual dirt scheduling and register a night receiver fixture |
| [F1287](log/F1287.md) | 2026-12-10 | Verify dirt inputs for all four native wheel finishes |
| [F1286](log/F1286.md) | 2026-12-10 | Move Codex evidence and build state off drive D |
| [F1285](log/F1285.md) | 2026-12-10 | Measure the native wheel dirt buildup within one trace |

Older entries: [log/INDEX.md](log/INDEX.md).

<!-- log-index:end -->
