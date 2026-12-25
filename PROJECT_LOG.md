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
| [F1836](log/F1836.md) | 2026-12-25 | Faster race loading: livery background fill by border blocks, SHA-256 with CPU instructions |
| [F1835](log/F1835.md) | 2026-12-25 | Sun shadow lists in one pass, half the work |
| [F1834](log/F1834.md) | 2026-12-25 | Phone main thread: a cheaper simulation tick, and no work for effects that are off |
| [F1833](log/F1833.md) | 2026-12-25 | The player's car breaks stacks ahead of it above 15 m/s, as the original does |
| [F1832](log/F1832.md) | 2026-12-25 | Dynamic render height pauses under the warm-up and loading cover and takes back slower steps |
| [F1831](log/F1831.md) | 2026-12-25 | Rev counter shows the original's face for every car; the speed has three digits |
| [F1830](log/F1830.md) | 2026-12-25 | Phone freezes: parts ruled out; Washington with GSR 2 |
| [F1829](log/F1829.md) | 2026-12-24 | Menus in the original's metal letters: how the game draws them |
| [F1828](log/F1828.md) | 2026-12-25 | Cloud archive of Shibuya, open-code, spatial-audio and AI-row recordings |
| [F1827](log/F1827.md) | 2026-12-25 | Every track's scenery gets the original's lighting |
| [F1826](log/F1826.md) | 2026-12-25 | Cockpit gauge faces use the original's instrument program |
| [F1825](log/F1825.md) | 2026-12-25 | The eye adapts at the same pace at every frame rate |
| [F1824](log/F1824.md) | 2026-12-25 | Spectators: one body or card per pixel, live sunlight, shadows |
| [F1823](log/F1823.md) | 2026-12-25 | Benchmark load check no longer rejects good runs on Linux and macOS |
| [F1822](log/F1822.md) | 2026-12-25 | The car's shadow disc once is the phone's default |
| [F1821](log/F1821.md) | 2026-12-25 | GSR 2 at 100 % sharpness; the phone import accepts language patches |
| [F1820](log/F1820.md) | 2026-12-25 | Loose pieces keep their contact directions; tyre stacks against the original |
| [F1819](log/F1819.md) | 2026-12-25 | Anti-aliasing benchmark names the programs that disturb it |
| [F1818](log/F1818.md) | 2026-12-25 | Benchmark tool for anti-aliasing modes on Windows and macOS |
| [F1817](log/F1817.md) | 2026-12-25 | The soak presses Reset Vehicle at random moments |
| [F1816](log/F1816.md) | 2026-12-25 | Loading reads scene files and prepares the damage model faster |
| [F1815](log/F1815.md) | 2026-12-25 | Rivals' tyre smoke at the start matches the original; staged mistakes triple it |
| [F1814](log/F1814.md) | 2026-12-25 | Rivals run wide as often as in the original; the rise since v0.1.3 is side-by-side driving |
| [F1813](log/F1813.md) | 2026-12-25 | Broken props and bodies under lost parts keep their colour |
| [F1812](log/F1812.md) | 2026-12-25 | The phone's freezes came from the road's contact shadows: uniform buffer |
| [F1811](log/F1811.md) | 2026-12-25 | Canopies come loose and off as in the original |
| [F1810](log/F1810.md) | 2026-12-25 | A contact query without an answer drops only its pair |
| [F1809](log/F1809.md) | 2026-12-25 | Lights, windows and spoiler follow the part they sit on; the wipers leave with the windscreen |
| [F1808](log/F1808.md) | 2026-12-25 | Playable build of 6034317e7 |
| [F1807](log/F1807.md) | 2026-12-25 | Playable build runs the app tests one process each |
| [F1806](log/F1806.md) | 2026-12-24 | Garage look |
| [F1805](log/F1805.md) | 2026-12-25 | Fewer mesh lookups, smaller instance uploads and longer kept bind groups |
| [F1804](log/F1804.md) | 2026-12-25 | A broken barrier rail counts as an obstacle, so stuck rivals reverse again |
| [F1803](log/F1803.md) | 2026-12-25 | Run of the original shows its tyres outside the arch too |
| [F1802](log/F1802.md) | 2026-12-25 | Midnight Touge has oncoming civilian traffic |
| [F1801](log/F1801.md) | 2026-12-25 | Hanging parts ride on the road as in the original |
| [F1800](log/F1800.md) | 2026-12-25 | Tyre smoke is visible through the windscreen and blends on display values |
| [F1799](log/F1799.md) | 2026-12-25 | Shibuya's sky beams blend on display values, as in the original |
| [F1798](log/F1798.md) | 2026-12-24 | Phone display: buttons over the bars, FPS counter, cutout; collision sounds on Android; pale tyre walls and the brightness dips |
| [F1797](log/F1797.md) | 2026-12-24 | The headwind lifts a loose bonnet and tears it off |
| [F1796](log/F1796.md) | 2026-12-24 | Drawn wheels follow the original's limits |
| [F1795](log/F1795.md) | 2026-12-24 | A slow first start shows Loading instead of a plain brown window |
| [F1794](log/F1794.md) | 2026-12-24 | Loose pieces after a crash cost the simulation a third less |
| [F1793](log/F1793.md) | 2026-12-24 | Owner wish: shadows from lamps and headlights at night |
| [F1792](log/F1792.md) | 2026-12-24 | Android package of v0.1.4 replaced |
| [F1791](log/F1791.md) | 2026-12-24 | A shallow road contact far from the origin no longer pushes a car through the road |
| [F1790](log/F1790.md) | 2026-12-24 | Damage icons beside the dial, and a phone's own hints in the pause menu |
| [F1789](log/F1789.md) | 2026-12-24 | The original at 1280x720 and 2560x1440 for comparisons |
| [F1788](log/F1788.md) | 2026-12-24 | San Francisco traffic against seven recordings: no difference proven |
| [F1787](log/F1787.md) | 2026-12-24 | Publish DRIG v0.1.4, the Christmas release |
| [F1786](log/F1786.md) | 2026-12-24 | Owner decisions on graphics work after v0.1.4 |
| [F1785](log/F1785.md) | 2026-12-24 | The Android app has the icon of DRIG's RecompLauncher page |
| [F1784](log/F1784.md) | 2026-12-24 | Reset Vehicle with a steering wheel no longer takes a rolling car out of the race |
| [F1783](log/F1783.md) | 2026-12-24 | A loose door that fell shut no longer drops an unseen body below the world |
| [F1782](log/F1782.md) | 2026-12-24 | Owner decisions on the loose bonnet and the menu lettering |
| [F1781](log/F1781.md) | 2026-12-24 | The margin rows show Original without a slider |
| [F1780](log/F1780.md) | 2026-12-24 | Render-thread profile closes row 480; lamp marking per-vertex projection rejected |
| [F1779](log/F1779.md) | 2026-12-24 | Release comparison v0.1.3 against the v0.1.4 candidate and crowd layers on the owner's PC |
| [F1778](log/F1778.md) | 2026-12-24 | A hull point without a face no longer takes a car out of the race |
| [F1777](log/F1777.md) | 2026-12-24 | Race HUD margins count from the screen edge |

Older entries: [log/INDEX.md](log/INDEX.md).

<!-- log-index:end -->
