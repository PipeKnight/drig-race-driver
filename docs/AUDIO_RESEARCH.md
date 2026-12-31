# Audio audit against the original (F422)

18 October 2026, Claude Code. Static analysis of the private unpacked image
`local/compatibility/grid-unpacked.exe` (SHA256 `aac46a64…4514`, base 0x400000)
plus decoding of the purchased `audio/` tables. GRID was not launched and no
audio was captured. Earlier audio work: [engine research](ENGINE_AUDIO_RESEARCH.md),
[engine control](ENGINE_AUDIO_CONTROL.md), [continuous engine](CONTINUOUS_ENGINE_AUDIO.md),
[tyre research](TYRE_AUDIO_RESEARCH.md), [tyre audio](TYRE_AUDIO.md),
[native capture](GRID_AUDIO_CAPTURE.md).

Labels: **[O]** observed in instructions or data; **[I]** interpretation.

Private evidence: Ghidra 12.1.4 pseudocode under `local/behavior/`
`20261018T1805095405303Z` (41FAE0 loader, 41F570 constructor, 42B570 reload),
`20261018T1806256670212Z` (427DC0, 427ED0 update), `20261018T1807357765524Z`
(4139F0 camera map, 411C10/411D40 mode set, 42DA50, 457BE0),
`20261018T1809287455802Z` (camera class constructors), `20261018T1817507475196Z`
(43EC80 audio start-up, A22480 backend init). Capstone listings and the Python
table decoders used are in the session scratchpad only; the decoded tables are
reproducible with `tools/binxml_tree.py`-style reading of the purchased files.

## 1. What the original has

`audio/dev.xml` lists 24 switchable systems **[O]**: panel, speech, gear,
aspiration, particulate, swooshes, zingers, risers ("rissets"), hud,
animatedObjects, playerCar, AICars, primaryImpacts, surfaces, ambience, engine,
displacement, suspension, scrape, damage, wind, crowd, music, trackProps.

Banks (`CMSamples.dic`, 124 banks / 2,858 samples) **[O]**:

| Area | Banks / data | Content |
|---|---|---|
| Engine | `eng_<car>.WIP` ×45, `cars/<car>engine.ini` | 6 loops dn/up/up_load × en/ex (F273) |
| Mechanical | `mec_<car>.WIP` ×45, `cars/<car>gear.ini` | 01–08_gear whine loops, clunk1–3, detloop1–3 (backfire), dump1–2 + pip1–2 (blow-off), turbo_hiss, turbo_spindle, start, stall |
| Generic mechanics | `car_genmec.WIP` | handbrake on/off, damage loops (brake, engine, gear, steering, suspension), rim roll/scrape, tyre blow/flap, wheel separation, steam, airbrake, revsig |
| Surfaces | `car_surfaces.WIP` | 185 loops: roll/peel/slide/skid/scrub per surface, kick-ups |
| Collisions | `car_collisions.WIP` (307), `CollisionInfos.bin`, `ImpactVarieties.bin` | land/side/front-back/top hits, yaw/pitch displacement, suspension, scrapes, part separation/dangling/crack/smash, glass and metal particulates, crumple, sweeteners |
| Track props | `env_trackprops.WIP` (300), `audioProps.bin` | break/impact/object sounds per prop type |
| Sense of speed | `env_swooshzing.WIP` | swooshes (medium, small, tunnel, over), zingers, WindSlow/WindFast |
| Crowd | `env_crowd.WIP` (129) | group and grandstand boo/excite/gasp/idle/scream |
| Ambience | `loc_{europe,japan,milan,usa,yoko}.WIP`, `autoplaybanks.bin` | ambience/race-ambience/wind/insect loops, one-shot birds, planes, distant |
| HUD | `audiohud.WIP`, `fe_fx.WIP`, `FEMappings.bin` | countdown, race lights, drift combo/score, flashback, results screens; front-end UI |
| Speech | `speech/<lang>/`, `eventSpeech.bin`, `audioEventSpeech.bin` | team radio / spotter events |
| Music | `Music/music01–08.WIM`, `raceend.WIM`, `replay1–2.WIM`, `femusic*.WIO` | race, race end, replay, front end |
| Garage ambience | `gar_level1–5.WIA` | garage bed and one-shots (§56) |
| Mix | `GroupModeVolumes.bin`, `effects.bin` | group levels per mode and camera (§2); effects presets (not decoded here) |

## 2. The group mix [O]

`41F570` builds a table of 21 group names (0x28-byte records at +0x600) in
this order: Exhaust 0, Engine 1, Turbo 2, Gearbox 3, Panel Coll 4, World Coll 5,
Wheels 6, Skids 7, Displacement 8, Other Mech 9, Race Music 10, Crowd 11,
Ambience 12, Global Ambience 13, Codriver 14, 3DSpeech 15, HUD 16, AI 17,
Music 18, Speech Level 19, Sense Of Speed 20. Modes (at +0x948): Normal 0,
Talking 1, Crashed 2, Paused 3, StartLine 4, Intro 5, EndOfRace 6,
PausedReplay 7, Transition 8, PlatformModifier 9. Cameras (at +0xAD8):
Internal 0, Bonnet 1, Chase 2, Detached 3, DetachedMultiCar 4, FrontEndCamera 5.
This confirms the group numbers in the tyre (413E50: player roll 6, others 7,
AI 0x11) and engine (4223D0: player Engine 1 / Gearbox 3 / Exhaust 0, AI 0x11
for all three) constructors.

Loader `41FAE0` reads `GroupModeVolumes/Platforms/PC`: Master volume to +C2C,
the PC `Mode` (PlatformModifier) to mode row 9; then every `Modes/Mode`
(attackTime to +BC8+4·mode, groups to +18+4·(21·mode+group)) and every
`Cameras/Camera` (groups to +360+4·(21·camera+group)). Unmatched names are
ignored; unset mode cells keep -48, camera cells 0 (41F570).

Per-frame `427ED0`, for each group g:

```
target = mode[current][g] + mode[9][g] + camera[c][g] + trim[g] + master'
```

`master'` (+C30) moves toward Master (or -48 when +C34 mutes) at 48 dB/s.
On a mode change the published value moves linearly in dB from the previous
mode's target over `attackTime(new) (+C3C)` seconds. The result is published
as the group's volume parameter.

PC values (dB):

| | Exhaust | Engine | Turbo | Gearbox | Wheels | Skids | AI | Crowd | Ambience | HUD | Music | Speech |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| Master | -3 (all) | | | | | | | | | | | |
| PlatformModifier | 0 | 0 | 0 | 0 | -0.5 | -2 | 0 | -1 | -1 | -1 | -1 | -1 |
| Normal | 0 (all groups) | | | | | | | | | | | |
| Chase | -4 | -11 | -48 | -20 | -5.5 | -3 | -6 | -3 | -22 | -5 | -2.5 | -1 |
| Bonnet | -11 | -5 | -11 | -15 | -3.5 | -2 | -5 | -3 | -22 | -6 | -2.5 | -1 |
| Internal | -7 | -6 | -11 | -7 | -2.5 | -2 | -5.5 | -9 | -26 | -6 | -2.5 | -1 |

(Full 21-group rows for all modes and cameras are in the purchased file.)
Paused mutes every car/world group (-48) and keeps Global Ambience/HUD;
StartLine lowers AI by 3 dB; Crashed drops engine, exhaust, turbo, gearbox,
wheels and ambience by 24 dB; EndOfRace lowers mechanics and silences
ambience.

Steady race (Normal, Chase): Engine -14, Exhaust -7, Wheels -9, Skids -8,
AI -9 dB. The F275 "observed Chase offsets -14/-7" are exactly this table.

### Audio camera [O]

`4139F0` sets the audio camera from the active view object: a flag at
+0xFC → Internal; mode EndOfRace → DetachedMultiCar; otherwise by the view's
class type at +0x6C: 0 → Chase, 1 → Bonnet, 2 → DetachedMultiCar, 3 → Internal.
The type comes from base constructor `817D60(type)`: the Chase class (vtable
0xD00278, name "Chase") passes 0, Mounted (vtable 0xD00008) 1, Head (vtable
0xD00140) 3; other classes pass 2. So bumper and bonnet use the **Bonnet**
row, head-cam the **Internal** row, chase views the **Chase** row. The +0xFC
flag's meaning is not established.

### Volume sliders [O]

`4124A0(kind, v)` converts a slider value v in [0, 1] to dB:
v ≤ 0 or v < 0.1 → -48; v ≥ 1 → 0; otherwise -24·(1-v). `411DE0` writes it
as a trim: kind 0 (Effects) to groups 0–9, 11–13, 16, 17, 20; kind 2 (Speech)
to 14, 15, 19; kind 3 (Music) to 10, 18. The port previously scaled the
Effects slider linearly.

## 3. Backend level, distance and Doppler [O]

`A2DE87` calls `alDistanceModel(0)` (AL_NONE) and `alDopplerFactor(0)`:
OpenAL applies no distance attenuation or Doppler. `A23B70` computes the
level of each voice in software:

```
d = |emitter - listener|                     (A2E070, stored +C4)
if d >= MaxDistance:                level = -96.3 (silent)
else:
    dist = 0                                  for d <= MinDistance
    dist = floor·((d-min)/(max-min))^(1/rolloff)   otherwise
    level = voice + group + dist + direction term
    if level <= floor:              level = -96.3
gain = 10^(level/20)                           (A2C990, AL_GAIN 0x100A)
```

`floor` and `rolloff` are set by `A22480` from the `43EC80` defaults:
**floor -48 dB, rolloff 0.5** (exponent 2), clamped to [-70, -30] and
[0.1, 10] with "CMStreamSystem" warnings; speed of sound 343 is stored
alongside. No game file overrides them (searched install text/XML).
Min/max distances come from the AudioVariety presets (Engine/Exhaust 10/175,
surfaceloops 15/50, skidloops 10/20, crashimpact 4/40, ...), with the tyre
peel and skid overrides 10/50 (TYRE_AUDIO_RESEARCH §4).

A direction term (fpatan of the listener-relative position, five shapes
selected per group via A240D0: (cos+1-2), 10·(cos+1-2), -20|sin|, -20|cos|)
is added before the floor test. Which groups use which shape is not
established. Groups with flag +1C (2D groups) skip distance entirely.

Interpretation **[I]**: the listener is the rendered camera; 3D panning is
left to OpenAL (positions are still published), so the original output is
stereo/positional while the port mixes mono.

## 4. Gap table

| Area | Original [O] | Port before F422 | Port after F422 |
|---|---|---|---|
| Engine loops by RPM/load | 6 loops, 12 voices, 4371C0 scheduler (F275) | ported (F273–F275) | unchanged |
| Engine group level | Engine/Exhaust groups via table, camera-dependent | fixed Chase -14/-7 | table + audio camera + floor gate |
| Gear shift (wobble, mix, whine) | engine.ini [Physics] GearUp/GearDown mix/wobble, gear.ini GearWhine/Envelope, mec_<car> 0x_gear loops, clunks | none | none (next) |
| Turbo, blow-off, backfire | mec_<car> turbo_hiss/spindle, dump/pip, detloop; Turbo group | none | none |
| Tyres, player | 4 wheels × 5 categories, Wheels/Skids groups | ported (F282), authored -12 dB bus | Wheels/Skids levels, per-wheel distance, floor gate |
| Tyres, AI cars | wheel object 0, peel/slide/skid, AI group | none | ported |
| Kick-ups | 4443D0 one-shots, player | none | none |
| Collisions, scrapes, parts, glass | car_collisions + CollisionInfos/ImpactVarieties | none | none |
| Damage loops | car_genmec damage, rim, tyre blow | none | none |
| Handbrake | hbrakeon/off | none | none |
| Wind | WindSlow/WindFast, Sense Of Speed group | none | none |
| Swooshes, zingers | env_swooshzing, listener ray probes (never run, §52) | none | none |
| Other cars' engines | same engine model, AI group, distance law | own car model; authored 0.6·10/d | AI group + emitter distance law |
| Doppler | game-side Doppler parameter (+58); OpenAL factor 0 | none | none |
| 3D position/panning | OpenAL positional sources (stereo) | mono | mono |
| Direction term | A23B70 per-group shapes | none | none |
| Crowd, ambience | env_crowd, loc_*, autoplaybanks | none | none |
| Track props | env_trackprops/audioProps (§53: hit, break, uproot, loose pieces) | none | hit, break, uproot, loose pieces and car parts (§53.7) |
| UI / HUD | fe_fx, audiohud (countdown, lights, drift, results) | none | none; F452: lights, drift, flashback (§7.6) |
| Spotter / team radio | speech banks, eventSpeech | none | none |
| Music | WIM/WIO/WIA streams; Race Music/Music groups | none | none |
| Mix modes | Paused/StartLine/Crashed/EndOfRace/... with attack | pause silences | pause silences; StartLine (§10) and Crashed (F496, §13.1) driven; other modes not driven |
| Sliders | dB law, three sliders → group trims | Effects linear | Effects dB law; Speech/Music have nothing to trim |

## 5. Ported in F422

- `grid_tools::audio_mix`: reads `GroupModeVolumes.bin` (`Table`), the
  427ED0 steady-state sum, the audio camera of a view kind, the 4124A0 slider
  law, the A23B70 distance law and floor gate. Asset test: Chase gives
  Engine -14, Exhaust -7, Wheels -9, Skids -8, AI -9.
- Engine mixer: `bus_db` (engine, exhaust) replaces the hard-coded offsets;
  voices at or below -48 dB after the group are silent (previously only the
  voice itself was tested against -48). Default `CHASE_BUS_DB` keeps offline
  probes at the old levels.
- Tyre mixer: per-wheel, per-category level; `BUS_GAIN` (-12 dB authored)
  removed. `Driver::opponent` runs the AI variant (wheel 0, no roll/scrub,
  no suspension term).
- App: the audio camera follows the shown view; the listener is the
  `ViewerCamera`; Effects Volume is a dB trim; opponents use the AI group
  and per-emitter distance (carsetup EngineBay/Exhaust offsets) and get tyre
  voices.

Interpretations and simplifications **[I]**:
- Only the Normal mode is driven (pause keeps its existing silence). Mode
  triggers (StartLine, Crashed, EndOfRace) are called from game flow at
  411C10/411D40 call sites not traced here. (Superseded: StartLine and the
  Crashed mode, F496 §13.1, were ported later.)
- Master smoothing (48 dB/s from 0 to -3 at start-up) is not modelled.
- The direction term, 3D panning and Doppler are not ported (mono mix).
- The player car's emitters use the same distance law; with the chase
  camera they are inside the minimum distance.

## 6. Next

1. Gear-shift effects of 451770 (GearUp/GearDown mix and wobble from
   `<car>engine.ini` [Physics]) and gear whine (`<car>gear.ini`, mec loops).
2. Turbo/blow-off/backfire (aspiration system) for turbo cars.
3. Collision and scrape one-shots from the existing contact events.
4. Stereo output with the original positional model and Doppler.
5. Mode triggers (StartLine on the grid, EndOfRace after the finish).

## 7. HUD, collision and output-path research (F452)

19 October 2026, Claude Code. Static analysis of the same unpacked image by
three read-only research passes (capstone listings; Ghidra 12.1.4 output in the
worktree `local/gtfix/decomp/pan1`, `pan2`, `coll1`–`coll5`; decoded tables in
the main checkout `local/audio/` including the new `ImpactVarieties.tsv`).
GRID was not launched.

### 7.1 HUD (group 16) [O unless marked]

- One manager, `cmr6_audio_h_u_d_manager.cpp`, Play 0x43E770. Names map to
  sounds through `FEMappings.bin` (loader 0x45D4A0; 165 `Effect` entries
  `name variety volume pitch pan [monophonic]`; record 0x3C: +0x28 volume dB,
  +0x2C pitch, +0x30 pan, +0x34 variety, +0x38 monophonic).
- In a race the wrapper 0x440E10 prefixes `low_` (front-end flag
  `[mgr+0x29064] == 0`), e.g. `race_light_red` becomes `low_race_light_red`.
- Every entry has pan 0: group 0x10 (HUD), no position (2D). Pan ≠ 0 would
  use group 15, distances 1/50 and position (pan·10, 0, 0); the data has none.
- Volume clamp(v, −48, 0) dB, pitch clamp(p, 0.5, 2) (0xCB0BC0, 0xCAF88C,
  0xCB8DA4); the race lights' +6 dB therefore play at 0 dB.
- 20 polyphonic slots (+0x768, 12 bytes); with none free the play is dropped.
  In-race callers pass (a2 = 0, a3 = 1), so retriggering the same effect is
  allowed. Monophonic effects ping-pong between +0x864/+0x868; in a race only
  `low_leaderboard_ud_hover` is monophonic.
- Sample choice 0x413B80: uniform random without an immediate repeat.
- `audiohud` bank: 87 samples, 40 kHz. **Format flag 0x20 is interleaved
  stereo**: A29B0C tests format & 0x200000 and A29B89 selects
  AL_FORMAT_STEREO16 (0x1103) instead of MONO16 for WIP banks; 0x10 loops.
- Triggers:
  - start lights: `StartLightsMessage` handler 0x63E710 (state 0 red, 1 green;
    skipped if the message's silent byte +8 is set). The normal start
    0x6CE350 posts red. With the board loaded, 0x6CE070 already moves the
    index to numStages−3. At 1 s intervals (0x6CE383), 0x6CE260 then posts
    red and finally green. Thus **two** red cues, independent of texture
    count. The earlier numStages−2 interpretation missed the index jump.
    See [Start lights](RACE_MODE.md#start-lights) for the video check;
  - drift scorer (player only, sound object +0x78): `drift_score_up` every
    score step (0x643E3D); `drift_activate` when a drift is counted with combo
    0, else `drift_combo_x{min(combo+1, 10)}`; `drift_rating_x{r}` with r the
    rating before the increment (0x643F78); `drift_valid_close` on leaving the
    close zone armed (0x644038); `drift_combo_bank` at the bank unless banked by
    the race end (0x63C552); `drift_combo_fail` in fail_combo past its guard
    (0x6304BC); `drift_countdown_1` from `sfx` notes on the `Osd/dial2.pssg`
    combo-timer animations (not in code; not ported);
  - flashback: `system/states.bin` StateFlashbackTransition `playSample`
    `flashback_shot_1`, `_2`, `zoomup`, 1.0 s apart;
  - the OSD "timer" box (0x6AD220): `countdown_timer` on each whole second and
    `countdown_go` at 0 (which modes show the box was not traced; not ported);
  - race intro, outro and results screens: front-end code (not traced).
- There are no lap, split or position beeps (`split_pos` is only in the
  placeholder FIXMEVAR variety).
- HUD group levels: Master −3, PlatformModifier −1, modes Intro/Transition +5
  (Paused 0, so the HUD stays audible when paused), cameras Chase −5,
  Bonnet/Internal/Detached −6. A race light in Chase plays at −9 dB plus the
  Effects trim.

### 7.2 Output path, panning and Doppler [O unless marked]

- The game never calls `alListener*` and never sets AL_SOURCE_RELATIVE: the
  OpenAL listener stays at the origin facing −Z, and the game transforms every
  voice position into listener space itself (A23DC0): rel = (p − L)·M⁻¹ with M
  the group listener's orientation (translation zeroed). Orientations are
  converted with diag(1, 1, −1) (436030 → 42C3A0).
- AL_POSITION comes from two `alSource3f` sites in CMStream_Update (a2c93a 2D,
  a2cbd8 3D); AL_GAIN = 10^(level/20), 0 below −48 dB on the 3D path.
- Four listeners (433AA0): 0 2DFlat, 1 Car, 2 Camera, 3 3D_Speech.
  - Car listener: Exhaust 0, Engine 1, Turbo 2, Gearbox 3, Panel Coll 4,
    Wheels 6, Skids 7, Displacement 8, Other Mech 9 (and Codriver 14, 2D).
  - Camera listener: World Coll 5, Crowd 11, Ambience 12, AI 17.
  - 3D_Speech: Race Music 10, 3DSpeech 15.
  - Not3D (group flag +0x1C) on 2DFlat: 13, 14, 16, 18, 19, 20; no distance,
    direction or Doppler; played centred.
  - Car listener pose (43F7A0): Internal/Bonnet use the camera orientation with
    the car's velocity; Chase blends from the car pose to the camera with
    t = clamp((acos(camFwd·carFwd) − π/6)·3/π, 0, 1) (base point not
    reconstructed). The port measures player-car emitters from the camera.
- Direction term: the selector is the listener property `PolarPattern`
  (descriptor EBF730, +0x64), read by A240D0 inside A23B70; θ = atan2(x, z) in
  listener space; shapes 1: 10·(cos θ − 1), 2: −20|sin θ|, 4: −20|cos θ|,
  5: cos θ − 1, others 0. Its only writer is the listener constructor A30200
  (0) and no data file names it, so in the shipped game every listener is omni
  and **the term is always 0** [O reading, I conclusion].
- Doppler (3D path, a2cc1d–a2cd14): v = dot(pos, vel)/(|pos| + 0.01) (positive
  receding), f = c/(c + v) for v > −c else 0, c = 343; AL_PITCH =
  clamp(f · rate ratio, 0.5, 2). vel = (voice velocity − listener velocity) in
  listener space × the voice's Doppler property (+0x58, default 1). Engine
  voices get the car's rigid-body velocity, with Doppler 0 for the camera's own
  car outside the detached cameras (42EE20) [I on the condition
  `[obj+0x110]+0x6C == 0`]. Voices without a velocity (w = 987654) use the
  per-update position change, not divided by dt.
- The output layout belongs to OpenAL: the shipped `mixing="software"` opens
  "Generic Software"; the Speakers option is only logged ("will be over-ridden
  by Windows"). The pan law, speaker layout and any downmix are
  implementation-defined and cannot be reproduced 1:1.

### 7.3 Collisions [O unless marked]

- Per-contact listener 4563F0, registered per car (458EE8 → 996150) and called
  from the body handler 9EF360 with the solved contact: point, side-signed
  normal, other word, impact (+0x3C). `x = 10·impact/mass` (physical +0x3F0),
  then 4559C0(x, point, other).
- 4559C0: d = contact − car position (pose +A420); fdot =
  normalize(pose row 2)·normalize(d); local = d in the car frame (422200).
  - local.y > dim[+1B54] − 0.7: roof (PrimaryRoof and CarScrapeRoof, scrape
    mode 2); local.y < −dim[+1B28]: bottom, no sound. The dimensions come from
    `car+0x20 → +0x24 → 9960F0()` (meaning open).
  - Otherwise only when |d| > 0.5: fdot > 0.8 PrimaryFrontBack (mode 3),
    fdot < −0.8 PrimaryFrontBack (mode 4), else PrimarySides (mode 0 if
    fdot > 0, else 1).
  - Side and roof hits zero the airtime accumulator +A4B0.
- ImpactVarieties.bin (loader 45B040; children in file order give CI soft, med,
  hard): PrimaryFrontBack = carFBSoft/Med/Hard, PrimarySides = carSide*,
  PrimaryRoof = carTop*, PrimaryBot = carLand*, YawImpact, PitchImpact, Crump.
- 4535A0(IV, x, pos): nothing below soft.minVel; soft if x is in its range,
  else med if in its range, else hard. 435EA0: t = clamp((x − minVel)/(maxVel −
  minVel)); volume and pitch lerped (no random pitch); skipped below −42 dB;
  setters clamp to [−48, 0] dB and [0.5, 2]. Cooldown per variety: skipped
  while elapsed ≤ T; on a play T = (rand % 3 + 1)·0.1 s. Player hits above
  hard.minVel switch the mix to Crashed (411C10, attack 0.2 s). Then
  sweeteners: HighSweetenerInfo (x ≥ 40), LowSweetenerInfo (x ≥ 15), with
  the same per-variety cooldown, and silent in the shipped data (§11;
  corrected in F490, this line first said "without cooldown").
- Curves (CollisionInfos): FrontBack soft/med/hard 3–10/10–30/30–60,
  −3..0/−2..0/−1..0 dB, pitch 0.85–1.1; Sides/Roof 2–8.9/8.9–22.35/22.35–40,
  same dB, 0.85–1.2; High sweetener 40–75, −20..−9 dB; Low 15–50, 0 dB.
- Varieties: car{FB,Side,Top,Land}{Soft,Med,Hard} (fb_soft01–06, fb_med01–06,
  fb_hard01–09, side_/roof_/land_*01–03), preset crashimpact 4/40 m;
  LowSweeteners crashlfesweet 8/40; HighSweeteners crashimpact.
- Groups (43B1F0): player Panel Coll 4 (impacts, scrapes, sweeteners, parts)
  and Displacement 8 (yaw/pitch); AI cars group 17; props World Coll 5.
- Position: the player uses the car-relative offset d (Car listener); AI cars
  the world point.
- Landing: airtime in seconds (while 410850, airborne [I]) into PrimaryBot at
  touchdown.
- Scrape loop (453710, per frame 458780): one voice per car on the other
  surface's `carscrapeColInfo` (audio material); gates by mode (horizontal
  speed > 0.3 / 0.1 / 1.0), a contact this step and x > 1; envelope g = 0 at the start (§10),
  refreshed (g = 1 above 15 m/s, else +0.1) and halved per frame when slow or
  the impulse accumulator < 5; player volume lin2dB(|v|·0.04·gv) with 5 %
  −24 dB drops and −(rand % 9) dB jitter, smoothed by 1/3 per frame; pitch
  clamp((|v|/45 − 0.8)/0.7, 0, 1) (at least 0.5 by the setter). These
  per-frame rules depend on the frame rate.
- Displacement (4486E0, player, every frame): yaw = |Δω.z|, pitch = |Δω.x| of
  the world angular velocity per frame into the Yaw/Pitch varieties on group 8;
  frame-rate dependent (F320 rule).
- Not traced: part separation and impact sounds (43BB10, 43C0C0, 44D9D0),
  crump, glass, AI scrape volume. (How the Crashed mode ends was traced later: §13.1, F496.)

### 7.4 Wind, swooshes, kick-ups and handbrake [O unless marked]

Evidence: Ghidra output in the worktree `local/gtfix/decomp/wind1`–`wind4`; scratchpad `wind/`.

- **Wind**: CollisionInfos `WindSlow` (minVel 4.4, maxVel 80, −48..−10 dB, pitch 0.5) and
  `WindFast` (4.4–80, −48..−13 dB, pitch 0.5–0.7); varieties `wind_slow`/`wind_fast` in
  `env_swooshzing` (loops, preset 4_50: 5/50 m). The car-audio manager constructor 43CF10
  resolves them into M+0xF8/+0xFC (string references 43D4E8, 43D515), but no reader of those
  fields was found. The `wind` dev switch (+0x4C8C) is set and registered but never read, and
  no play call passes group 20 (Sense Of Speed). [I] In the shipped PC build the wind loops are
  loaded but never started; not ported.
- **Swooshes** (`cmr6_audio_swoosh_manager.cpp`, constructor 441F40, update 44E860): six
  varieties and `Swoosh_Info` (1.2–1.75, −12..−2 dB). Zingers are −96 dB in the data (silent).
  The trigger values come from five listener ray probes, and the update never runs in the
  shipped build because its ready byte is never set: §52 (row 207, superseding the "writer not
  found" of F452). Not ported, and nothing to port.
- **Kick-ups** (4443D0, player only, per wheel and audio update):
  p0 = 0.05·v·(material token ≠ 0 ? kickupMultiplier·10 : 1); a per-wheel counter redraws
  scale = 0.005·(rand % 200) every 60 + rand % 180 updates; p = weight·p0·scale, where weight
  is 1 plus 20·peel² while peeling. If rand % 100 < (int)p, x = 0.1·(rand % 10) selects the
  ImpactVariety's first CollisionInfo (only it can match x ≤ 0.9): KickupSmall (−8..−3 dB,
  pitch 0.85–1.15) or, on grass, GrassKikCrunch. Samples s_sml1–15 / s_veg_crunch01–06 in
  `car_surfaces` (one-shots), group 6 (Wheels), preset kickup 10/20 m, no cooldown, Doppler 0.
  Probability is per frame (frame-rate dependent). Not ported yet.
- **Handbrake**: hbrakeon/hbrakeoff (car_genmec) are resolved into M+0x128/+0x12C, but no
  reader was found [I: unused like wind].
  Corrected in F582: 43C320 reads them (through [[car +0x2C] +0x18] = M+0x70, +0xB8/+0xBC) and
  plays them on the edges of input 9961B0(8), player only, from 457BE0 (§26).

### 7.5 Crowd and ambience [O unless marked]

Evidence: worktree `local/audio-crowd-research/`, `local/gtfix/decomp/crowd1`–`crowd8`.

- The location bank comes from `database.bin` `track_model.local_audio_ambience` (Donington
  and most of Europe `loc_europe`, Le Mans `loc_lemans`, Japan `loc_japan`, Yokohama
  `loc_yoko`, USA `loc_usa`). The autoplay manager 0x461430 looks up an AutoPlay of that name
  (case-insensitive); there is none for loc_europe/japan/lemans, so those start silent.
  `tracks/*/ambience_triggers.xml` boxes (`AMBIENCE_REVERB`, SETTING = AutoPlay name) switch
  the active AutoPlay when entered [I]; Donington has three boxes, all `loc_britcir`.
- There is no 2D bed in a race. 0x44D420 spawns at most one voice per tick:
  `random(0, 50) ≤ density·clamp(10·v, 10, 100)`, then a uniform sample, `random(0, 1) ≤
  probability`, a free slot of 96 and the maxLoopers limit. The voice is positioned near the
  listener (spawn geometry partly traced). Gain per tick: lerp(minVol, maxVol, fade·speed
  band) + `autoplay` CI (0 to −40 dB from 17 to 62 m/s) + lin2dB(fade over 30 ticks).
  Voices are freed beyond 117 m.
- Crowd (0x44E220): up to 35 of the visual crowd instances within 150 m of a point ahead of
  the car (70 m·linstep(1, 120, mph)); NormalCrowd / GrandStandCrowd presets by people count;
  excitement from `BroadcastMessage_EventMessage` (0x424B60), with overrides at the finish and
  in replays; gasps on `BroadcastMessage_CrowdRecoil` (0x41BCD0). Groups: Crowd 11,
  location Ambience 12.
- The port lacks the inputs (ambience triggers, autoplaybanks, crowd instances, race messages);
  not ported.

### 7.6 Ported in F452

- `grid_tools::hud_audio`: `FEMappings.bin` and `audioVarieties.bin` readers, the `audiohud`
  bank including stereo samples, the 20-slot player with the clamps above, and the start-light
  timing (`light_cue`). Asset test `shipped_hud_effects_load_and_play`.
- `grid_tools::drift::Scorer` queues the player's HUD cues (score step, activate/combo,
  rating, valid close, bank unless at race end, fail; at most 64 queued).
- grid-app `hud_sound`: one stereo source on the HUD group (Normal row, camera, Effects
  trim; it stays audible when paused, as the Paused row keeps 0 for HUD). Start lights use
  the board's clock: red at two seconds and one second before GO, then green at GO.
  `light_cue` counts the active intervals, not all the XML textures: the first advance
  skips intermediate maps. Drift cues come from the player's scorer; flashback flashes
  play shot 1, shot 2 and zoom up.
- Not ported: the OSD timer box countdown_timer/go (modes not traced), drift_countdown_1
  (pssg animation notes), race intro/outro/results screen sounds, the monophonic leaderboard
  hover.
- The sample choice uses an authored LCG for the uniform no-repeat pick (0x413B80 uses the game
  RNG) [I].

## 8. Low frame rates (F453)

19 October 2026, Claude Code. Owner report: on the phone the sound becomes choppy below about
30 fps (log main checkout `local/android/phone-logs-20261019-0520/log-20261019-052045.txt`: a
12-car Donington race at 19–23 fps; engine and tyre audio running at 48 kHz). The original was
not run.

**Cause in the port [V code, V test].** The vehicles tick at 62.5 Hz (16 ms) in FixedUpdate,
and the engine and tyre mixers run on the audio thread in 16 ms blocks (768 samples). The
parameters (RPM, throttle, tyre voice targets) were published as one latest value per
rendered frame. At 20 fps Bevy runs about three ticks back to back per 50 ms frame, so the
audio thread saw only the last of them: the pitch and level stepped every 50 ms instead of
every 16 ms. The engine block applies its step and gain abruptly, and tyre pitch is applied
unsmoothed, so the 20 Hz stepping is audible.

**Audio-thread load [V, desktop].** Probe `grid-audio-load ROOT SECONDS UPDATE_HZ` (grid-probes)
renders 12 engine mixers and 12 tyre mixers (player 4 wheels × 5 categories, opponents wheel 0
peel/slide/skid) in 10 ms callbacks. Result: about 10 % of one desktop core (median callback
1.0 ms, slowest 1.9 ms of 10 ms); with every tyre slot audible, 28 %. The update rate does not
change the cost. A phone core is slower and competes with a CPU-bound game, so callback
deadlines are tighter there [I]; this was not measured on the phone. The rodio/Bevy mixing of
25 sources is not included in the probe.

**The original [O/I].** Its audio parameters are written once per rendered frame (the
car-audio update and the 427ED0 mix from the game loop; CMStream_Update sets the OpenAL
source properties), with the engine scheduler stepped by the frame delta. Its world also steps
once per frame, so no ticks are skipped; OpenAL mixes in its own thread with buffered output
(§7.2). At 60 fps the original therefore updates engine and tyre parameters every 16.7 ms.
No extra parameter smoothing beyond OpenAL's own was found [I].

**Fix.**
- `grid_tools::audio_pacing::Paced`: the game pushes one value per vehicle tick and the audio
  thread takes one per 16 ms block. When nothing new has arrived the last value holds. More
  than 4 queued values skip ahead to the last 2, and at most 8 are kept, so the two clocks
  cannot drift apart.
- Engine (`engine_sound`): `publish` (FixedUpdate after `drive_tick`) queues the player's and
  each opponent's control per tick. A change without a tick (pause, mute, finish, failure) is
  queued from the frame update. RPM and throttle advance per block. Audibility and the reset
  generation still follow the newest control within 64 samples, so pause and mute stay
  immediate.
- Tyres (`tyre_sound`): the per-tick driver pushes its voice targets; the decoder takes one set
  per 16 ms block. Levels and audibility are unchanged.
- At 60 fps one tick runs per frame and the mixers see the same values as before; the physics
  and the identities are unaffected (audio never writes physics).
- Tyre mixer: a voice with target 0 and gain below 1e-6 only advances its cursor, which saves
  mixing work for silent voices without changing the output.
- Diagnostic `GRID_FRAME_CAP_HZ=20` (desktop and Android) sleeps at the end of each frame to
  reproduce a slow device's frame rate.
- Tests: `a_slow_frame_reaches_the_mixer_one_tick_per_block` (three ticks pushed in one frame
  reach three consecutive blocks), `audio_pacing` units, and the existing pause/mute/reset test.

**Not verified**: listening on the phone after the fix; whether the phone's audio callback
also underruns (an Android log of output underruns would show it). If it does, the next steps
are a larger output buffer and mixing the 25 sources into fewer.

## 9. Collision impacts (F479)

19 October 2026, Claude Code. Static analysis (§7.3 and the worktree's
`local/gtfix/decomp/colldims`). GRID was not launched.

**Dimensions [O].** 4559C0 reads its roof/floor heights through
`[[audio car +0x20] +0x24]` → 0x9960F0 (`lea eax, [ecx+0xD240]`): the car description copied to
body +0xD240. Description +0x1B28 / +0x1B54 are body +0xED68 / +0xED94, written by 0x9E2030
from 0x99D180, the minimum and maximum of the `collision_main` points (CAR_COLLISION.md). So
the floor height is the lowest point's y and the roof the highest point's y, in model
coordinates (the Lacetti's floor is +0.103, as read live in BRAKING_REFERENCE). The tests are
at 455D7A (roof: local y > roof − 0.7, 0xCB0834) and 455DAD (floor: −floor > local y).

**Port** (`grid_tools::collision_audio`, grid-app `collision_sound`):
- Data: `car_collisions` (307 samples), the car_collisions AudioVarieties with their preset
  distances, CollisionInfos (presets plus per-info overrides) and ImpactVarieties (soft, med,
  hard in child order).
- Listener, once per vehicle tick (FixedUpdate after `drive_tick`, as F453), for every car:
  - contacts come from `Runtime::impacts()` solo and `multi.contact_impacts(k)` in a field;
  - x = 10·impact/mass;
  - `classify` (4559C0) uses the car frame of the physical pose, with heights compared in
    model coordinates (body − vehicle +0x1630) [I: the audio object's car matrix taken as the
    physical pose] (F490 removed this conversion, §11);
  - the soft/med/hard pick and curve follow 4535A0/435EA0;
  - one-shots quieter than −42 dB are skipped, and per-variety cooldowns of
    (rand % 3 + 1)·0.1 s are shared by all cars;
  - sweeteners at x ≥ 40 (High) and x ≥ 15 (Low).
- Mix: the player's one-shots play on Panel Coll measured from the car (the Car listener [I:
  the car's pose]), AI cars' on the AI group measured from the camera; A23B70 distance law
  with the variety's preset (crashimpact 4/40 m, crashlfesweet 8/40 m). One mono source with
  up to 32 voices [I]; the level is fixed when a voice starts.
- Not yet: the scrape loop (needs the other surface's audio material), landing (PrimaryBot by
  airtime), yaw/pitch displacement, part/glass sounds, stereo. (The Crashed mix mode came
  later: §13.1, F496.)
- Tests: `contacts_are_classified_like_4559c0`, `curves_interpolate_and_clamp`,
  `shipped_collision_data_and_listener` (the hard front hit plays carFBHard plus both
  sweeteners, the cooldown skips a repeat, the mixer plays).
- Not heard in a windowed race.

## 10. Scrape loop (F488)

19 October 2026, Claude Code. Static analysis: Capstone 5.0.6 listings of 0x453710, 0x4563F0,
0x436170, 0xA69930 and 0x413890 from `local/compatibility/grid-unpacked.exe`, the Ghidra
pseudocode of §7.3 (worktree `local/gtfix/decomp/coll4/{453931,455ebd,458c84}`,
`wind3/448810`), and constants read from the shipped `grid.exe`. GRID was not launched.

**Call site [O].** 4559C0 calls 453710 *before* the impact one-shot, and only when 436170 maps
the listener's material argument to an AudioMaterial. That argument is the other side's
material word of the event (9EF360 passes event[3 − side], which B0CFC0 fills from contact
+0x30/+0x34). The info is that AudioMaterial's preset `carscrapeColInfo`
(`*(*(material+0x28)+0x28)`); the roof passes a fixed entry of the car's impact table instead
(`*(…+0x18)+0xC`, taken as CarScrapeRoof [I]). Modes: sides 0 when the longitudinal cosine
is > 0 (0xD85A50 = 0), else 1; roof 2; front 3; back 4.

**Which info [O, data].** The AudioMaterial loop reads only `preset` (TYRE_AUDIO_RESEARCH §1),
so WALL, CAR_* and the other per-material `carscrapeColInfo` attributes are ignored. Every
preset names CarScrapeSideRoad except `grass` (CarScrapeSideOther). All three scrape infos use
the `scraping` preset (minVel 0, maxVel 1, minVol −24, maxVol −18 dB).

**453710 [O].**
- Speed gate by mode: horizontal speed (the car velocity with y masked, mask 0xCAF410) ≥ 0.3
  (modes 0/1, 0xCB0DCC), 1.0 (mode 2) or 0.1 (others). It also needs the audio car's body
  (+0x24), A69930 true (body +0x40C set this step; it returns the impulse accumulator +0x240,
  to which B0FC00 adds each solved contact's +3C × normal) and x > 1.
- No voice yet: the envelope +0xA328 = 0, the info is stored at +0xA324, the voice starts on its
  variety at the contact, the mode is stored, return. The info is never replaced, so a car
  keeps the surface of its first scrape for the race.
- Otherwise: if g < 1 it becomes 1 at a horizontal speed above 15 (0xCB3BA8), else g + 0.1;
  the position is the contact, replaced for mode 0 by 1.5 × the pose row at +0xA3F0 (the x
  axis), mode 1 by −1.5 × it, mode 2 by the +0xA400 row (y axis); then 448810 and the
  pitch/volume/position setters.

**458780, every frame for every car [O].** With a voice: g ≤ 0.1 sets the voice to −48 dB
(0xCB0BC0) and nothing else; otherwise g halves when |v| < 0.5 or |impulse| < 5 (0xCB093C),
the position is placed by the stored mode, and 448810 and the setters run.

**448810, the player only (+0xA4D8) [O].** t = the envelope's place between the info's minVol
(+0x5C) and maxVol (+0x60), 1 above both, so 1 for the shipped data. Pitch: s = |v|/45
(0xCB4AA0); 0 for s ≤ 0.8, (s − 0.8)/0.7 below 1.5, else 1 (the setter raises it to 0.5).
Level: lin2dB(|v| × 0.04 × t) (0x413890: −48 at or below 0, 0 at or above 1), −24 dB when
rand % 100 < 5, − (rand % 9) dB, then +0xA31C += (target − +0xA31C) / 3.

**Port** (`grid_tools::collision_audio` Listener/Mixer, grid-app `collision_sound`):
- Per vehicle tick: contacts first (453710 inside the listener), then `scrape_frame` (458780),
  as the original's step then frame order; the per-frame rules run per tick [I, F453 pacing].
- The other side's AudioMaterial: the port's contact material words are solver indices (always
  0), so for a packed track contact the triangle under it is queried again with a 0.25 m ray
  along the normal (`Runtime::track_surface_at`) and its mechanics name is the AudioMaterial;
  another car is CAR_; the boundary sheet and route props are taken as WALL [I]. All of these
  except grass resolve to CarScrapeSideRoad, so the choice only matters on grass.
- The impulse accumulator is summed from the car's solved records (impact × side normal), set
  when the car has any [I].
- AI cars run the same level and pitch rules [I: the original updates neither for AI voices,
  their level is not traced]. Emitter: the car plus the mode's offset for every car (the
  player is measured from the car, the AI group from the camera) [I: for AI cars the original
  writes the offset as a world position].
- One looping voice per car in the collision mixer, one sample picked at start; gain and pitch
  glide to the tick's targets over about 10 ms [I].
- Tests: `scrapes_follow_453710_and_458780` (start at 0, +0.1 / 1 above 15 m/s, offsets by
  mode, halving without impulse, gates, the AI group, roof info);
  `shipped_collision_data_and_listener` also checks the material → info map and that the loop
  keeps playing.
- Not yet: landing (PrimaryBot by airtime), yaw/pitch displacement, stereo. (Crashed mix
  mode: §13.1, F496.)
- Not heard in a windowed race (no rendered app runs at the coordinator's request).

## 11. Collision mix (F490)

20 October 2026, Claude Code. The owner on the F486 build: collisions are very loud, and
several at once or close together are unpleasant. Static analysis (Capstone 5.0.6 on
`local/compatibility/grid-unpacked.exe`: 42D580, 435940, 4535A0 tail, 43B9C0–43BAE4,
45DA46, A66760 → BF5F65) and the shipped data; a 12-car headless race traced through the
listener (`GRID_COLLISION_AUDIO_TRACE`, worktree `local/mix/`). GRID was not launched.

**Group levels match [O].** GroupModeVolumes, PC: Master −3, PlatformModifier Panel Coll
−1, AI 0; Normal 0; cameras Panel Coll Chase −6, Bonnet −5, Internal −5; AI −6/−5/−5.5.
So the player's impacts play at −10 dB (Chase), opponents' at −9, the player's engine at
−14 and exhaust at −7. The port already used this table.

**Sweeteners are silent in the shipped game [O].** 43B9C0–43BAE4 fill the car audio object:
+0xA6A8 = variety ParticulateMetal (read by 448810), +0xA6B0 = variety LowSweeteners (never
read again), +0xA6AC = variety HighSweeteners (only its +4 set to 1), +0xA69C =
CollisionInfo HighSweetenerInfo, +0xA6A0 = LowSweetenerInfo. 4535A0 plays the sweeteners
through 44F010 with the *info*, so the voice uses the info's variety. Both infos name
`variety=dummy`. Names are matched with A66760 → BF5F65 (CRT `_stricmp`), so "dummy"
resolves to `Dummy` (bank env_swooshzing, preset dummy 1/2 m), which has no Samples:
nothing plays. F479 played LowSweeteners (0 dB, crashlfesweet) and HighSweeteners on every
hit above x 15/40; that added extra, loud layers on top of the hits.

**Sweetener cooldown [O].** 4535A0 passes 1 as 44F010's seventh argument, which 435940
reads as its cooldown flag. With it set, the variety's timer (manager +0x50 + idx·0x28) must
have run past T, and T restarts at (rand % 3 + 1)·0.1 s, as for the impacts. F479 had no
cooldown here. Both infos share the Dummy variety, so they share one cooldown.

**Roof/floor heights [O, correction].** 4559C0 compares the contact's height in the audio
pose's frame directly with the description heights (description +0x1B28/+0x1B54). F479
subtracted the body offset (vehicle +0x1634, −0.39 m on the Lacetti), an assumption the code
does not make. With it, door-height car-to-car contacts (pose-frame y ≈ 0.38) were "roof"
hits (y > 1.42 − 0.7) and played carTop alongside carSide from the same crash. Underbody
contacts also missed the floor test. The 12-car trace (6000 ticks, Donington, DF01 and
characteristics), before → after:
- carTop one-shots 11 → 0;
- sweeteners played 4 → 0 (now "dummy", skipped by the mixer);
- roof scrape frames 117 → 0;
- side/front/back one-shots 18 → 21;
- at most 3 one-shots per tick, none roof.

**Request cap [O, not ported; §17.1].** 42D580 queues a one-shot only while manager +0x5B4C is
below 15, and increments it. No reset or decrement was found by displacement search (only
the constructor zeroes it), so its lifetime is open. It is not ported; per-variety cooldowns
keep the port well below 15 at a time.

**Still [I] / open.** The −42 dB gate and curves are unchanged. AL_GAIN per source and
the software mixer's summing and clipping belong to OpenAL. The port sums one-shots linearly
in one mono source. The Crashed mode (player hit above hard.minVel: engine, exhaust, wheels
−24 dB, attack 0.01 s) was not ported when this was written; it came later (§13.1, F496)
and makes the collisions stand out *more*. No rendered run (at the coordinator's request), so the result is not heard.

**Opponent engines louder than the player's [O table, I conclusion].** The owner reported
that an opponent sometimes sounds louder than the player's own car. Within the 10 m minimum
distance every engine emitter is at 0 dB distance attenuation (A23B70 law, Engine/Exhaust
preset 10/175 m), so the level is the group mix:
- Chase: player Engine −14, Exhaust −7; every AI voice (engine and exhaust) −9. A close
  opponent's engine layer is 5 dB above the player's own.
- Bonnet: player Engine −8, Exhaust −14; AI −8. The opponent's exhaust is 6 dB above the
  player's.
- Internal: Engine −9, Exhaust −10, AI −8.5.

So with the original's table a car beside the player can be louder than the player's own
car, as heard. The port measures the player's emitters from the camera, not the Car
listener, but both are within 10 m, which gives the same 0 dB. Several opponents within 10 m
add without a limit in the port; no AI engine voice limit was found in 451770 or 4223D0 (all
AI engine voices are on group 17). Port gaps that change this:
- the StartLine mode (AI −3 dB, attack 1.5 s) is not ported (row 71; its trigger and end are
  not traced). At the start every opponent is within 10 m and plays 3 dB louder than in the
  original;
- there is no positional panning (row 71). In the original a car beside the player sits on one
  side instead of on top of the player's engine.

To settle it live, read from grid.exe with a car alongside at the start and mid-race:
- the current mode index;
- the published group volumes of groups 0, 1 and 17 (427ED0's per-group parameter);
- each engine voice's AL_GAIN (the CMStream_Update 3D path) for the player and that opponent.

## 12. Stereo panning (F492)

20 October 2026, Claude Code. Static: §7.2 (A23DC0, CMStream_Update, PolarPattern) and the
backend's `alDistanceModel(AL_NONE)` with Doppler factor 0 (A2DE87, `audio_mix`). GRID was
not launched.

**What the original does [O].** The game moves every 3D voice into its listener's space
itself: rel = (p − L)·M⁻¹ with the listener's orientation. It hands that to OpenAL as
AL_POSITION, with the OpenAL listener fixed at the origin. The direction term is always 0
(PolarPattern is never set), distance is the game's own software law, and Doppler is off. The
only spatial cue left to OpenAL is the panning of that position. With `mixing="software"` that
is the "Generic Software" device, whose pan law is implementation-defined.

**Port.**
- `audio_mix::pan_gains` maps a listener-space position (x right, z forward) to equal-power
  gains on the horizontal azimuth, p = sin(azimuth), front and back alike, scaled by √2 so a
  centred voice keeps unit gain [I: the law].
- `grid-app::stereo` turns a mono decoder into interleaved stereo with a shared `Pan`, read
  every 64 frames, the gains gliding over about 10 ms [I].
- Listeners (433AA0):
  - the Camera listener for the AI group (opponent engines, tyres, impacts, scrapes) is the
    rendered camera;
  - the Car listener for the player's groups is at the player's car, facing the camera's way
    [I: 43F7A0's chase blend from the car pose to the camera is not reconstructed].
- Per source:
  - opponent engine and tyres: one pan per car, from the car's position (the tyres since §62: at their wheel);
  - the player's engine (EngineBay (0, 0, 4), Exhaust (0, 0, −4)) and its mixed four wheels:
    centred [I: per-emitter and per-wheel panning would need stereo inside those mixers; the wheels
    are apart since §62];
  - collisions: each one-shot is panned by its contact point at its start (the player's from
    the car, AI cars' from the camera), and each car's scrape loop by its emitter every tick;
  - HUD: already stereo and 2D (centred).
- Tests: `pan_is_equal_power_on_the_azimuth`, `mono_frames_become_panned_stereo_pairs`,
  `pan_follows_the_camera_orientation`, and the collision mixer's hard-right one-shot and
  centred scrape loop in `shipped_collision_data_and_listener`.
- Not heard (no rendered run).

## 13. Mix modes: StartLine (F493)

20 October 2026, Claude Code. Static: 411C10, 427ED0, 5791A0/579210, 41F9xx and the decoded
`system/states.bin` / `flow.bin` (`local/pause-menu/`). GRID was not launched.

**Who sets the mode [O].** No code pushes StartLine (4) as a constant; the 18 callers of
411C10 set Crashed (2, duration 0.2 s, from 4535A0 and 436480), Paused (3), PausedReplay (7),
Normal (0) or return to the remembered mode (+C24). StartLine comes from the race flow:
the state class with vtable CD77E0 reads `mode` (name lookup 4709D0 → 411AE0) and
`start_race` (5791A0); its enter method 579210 calls 411C10 through 470E40 and, with
`start_race`, 4120E0 (race-started flags, no mix change). `states.bin` defines eight
`StateAudioSetState` states (Intro, Paused, StartLine, Normal, PausedReplay, Transition,
Normal with `start_race`, EndOfRace). In the career and test-drive flows of `flow.bin`:
- `c_pre_set_audio_startline` wraps the pre-race sequence: head-cam decision, pan to the
  vehicle, then `startseq` (the start lights);
- `startseq`'s NEXT is `c_pre_set_audio_normal` = `set_audio_normal_start_race`, the green
  light;
- a restart from the pause menu goes `restart_race` → `c_pause_set_audio_startline` → the
  pre-race again.

**411C10 with duration 0 (persistent) [O].** Ignored if the mode is unchanged. Extra fade
time +C3C: 2.5 s (CB092C) when the fade being left came from Transition and the new mode is
Paused, 1.5 s (CB0BC4) when it came from EndOfRace and the new mode is StartLine. Then +BF4 =
old mode, +BF0 = new mode, the +BF8 timer restarts. With a nonzero duration (Crashed) the
mode is transient: 427ED0 returns to +C24 when the timer passes the duration minus the
attack.

**427ED0 per frame [O].** For each of the 21 groups, target = mode + platform + camera +
master' + trim. A group at its target counts as settled. Otherwise:
- while +BF4 ≠ +BF0: level = lerp(old mode's target, target, e / (attack[new] + extra));
- after that: level = lerp(current level, target, e / 1.5) (CB0BC4), e the time since the
  mode change, clamped to the target at t ≥ 1.
When 20 or more groups are settled the fade ends (+BF4 = +BF0, +C3C = 0).

**Consequence [O].** StartLine differs from Normal only in AI (−3 dB; attack 1.5 s, Normal's
0.15 s; asset test). On the first frame 20 groups are settled, so the attack-time fade ends at
once and AI follows the second law, both into StartLine and back to Normal: about 99.8 % of
the 3 dB within 0.5 s at 60 frames per second, exact by 0.8 s.

**Port.**
- `audio_mix::ModeMix`: 411C10's persistent set (with both extra times) and 427ED0's two laws
  on each group's mode term; `group_db` adds platform, camera, master and trim. The terms
  evolve as the published levels do while camera and trim stay constant [I]. Stepped at a
  fixed 60 Hz so the fade does not depend on the frame rate [I: the original steps once per
  frame].
- `grid-app`: `AudioMode` resource; `mix_mode` sets StartLine while the time trial's phase
  is Countdown (the start lights, also after a restart) and Normal otherwise, then advances
  with real time. The engine, tyre, collision and HUD levels use it. Free practice has no
  start sequence and stays Normal; the pre-race pan to the car is not part of the port, so
  StartLine starts with the countdown [I].
- Not driven: Paused (the port's pause keeps its own silence), EndOfRace, Intro,
  Transition, master start-up smoothing. Crashed is driven since F496 (§13.1).
- Tests: `start_line_lowers_ai_with_the_427ed0_fade` (first frame, 0.5 s, settle, back to
  Normal, idempotent set) and the asset test (StartLine = Normal except AI, attack 1.5).

### 13.1 Crashed (F496)

Static: 4535A0, 435EA0/435B20, 436300, 411C10, 427ED0; the Crashed row of `GroupModeVolumes.bin`
(`local/mix/gmv.txt`). GRID was not launched.

**Trigger [O].** 4535A0, after the soft-range test and only for the player's listener (+A4D8):
when x > the hard info's minVel it calls 411C10(Crashed, 0.2 s) (CB0830). If that returns true,
the one-shot's flag to 435EA0 becomes 0; 435EA0 passes it to 435B20 as its ninth argument, and
435B20 checks the per-variety cooldown only when that flag and its seventh are set. So the
crash hit itself is never cooled down. The other call site, 436300 (the "game broadcaster"
handler of queued play messages, registered at 45DB99), sets Crashed for a message whose +24
flag is set; that path is not ported.

**411C10 with a duration [O].** Refused (false) while the current mode is Paused, PausedReplay
or Transition, or when the mode is already current. The hold +C18 is the duration minus the
attack of the remembered mode +C24 when the duration is longer, else the duration; +C24 is
read before it is updated. +C24 then becomes the interrupted mode when that one was
persistent and not Paused, EndOfRace, PausedReplay or Transition. +C21 = (duration == 0).
427ED0, while +C21 is false and the timer passes the hold, calls 411C10(+C24, 0) and publishes
nothing that frame.

**Crashed row [O].** attackTime 0.01; −24 dB on Exhaust, Engine, Turbo, Gearbox, Wheels,
Ambience and Sense Of Speed; AI −6 dB; the rest 0. Eight groups differ, so the attack-time fade
runs fully.

**Consequence.** From Normal (attack 0.15): the engine, exhaust and wheels drop by 24 dB within
one frame, hold for 0.05 s (0.2 − 0.15), then return linearly over 0.15 s from the Crashed
level. From StartLine the hold is also 0.05 s (+C24 still Normal), and the return takes 1.5 s.
A hit while Crashed neither extends it nor bypasses the cooldown.

**Port.** `ModeMix::set_for` (the transient 411C10) and the 427ED0 return; `Listener::
contacts_crashing` asks for Crashed through a closure (the app's `Listening::crash`), and the
accepted hit skips its cooldown. `AudioMode` holds the mix behind a lock, and `mix_mode` sets
the flow's mode only when the flow changes, so a Crashed in between returns by itself.
`grid-opponent-race` keeps `contacts` (no mix). Tests: `crashed_ducks_the_engine_and_returns`
and the crash part of `shipped_collision_data_and_listener`. Not heard.

### 13.2 EndOfRace (F500)

Static: `local/pause-menu/flow.xml`, the EndOfRace row (`local/mix/gmv.txt`), 411C10. GRID was not
launched.

- [O] `c_post_set_audio_endofrace` (`set_audio_endofrace`) is the parent state of
  `results_show_screen` and the results screens. Entering the results through any link
  enters it, so the mix changes when the results appear, not at the finish line. Restart
  goes `restart_race` → `set_audio_startline`. The replays from the results use Transition
  and PausedReplay instead.
- [O] Row: attackTime 1.0; Exhaust and Engine −4, Turbo, Gearbox and Other Mech −13, Panel
  and World Coll −7, Wheels −10, Skids −7, Displacement −10, Crowd −3, Ambience −48,
  speech groups and AI −4, Sense Of Speed −7; Race Music, Global Ambience, HUD and Music 0.
  So the cars drop by 4 to 13 dB over 1 s, and the ambience goes.
- [O] 411C10 adds CB0BC4 (1.5 s) when the fade being left came from EndOfRace and the new
  mode is StartLine: a restart from the results fades back over 1.5 + 1.5 s.
- Port: `mix_mode` sets EndOfRace while the app's post-race stage is Results or a
  confirmation over it; the stats screen, drift scoreboard and wreck screen stay in the
  previous mode [I: their flow nodes lie outside the EndOfRace state]. Crowd and ambience
  go on at a race freeze since §57. Test: the EndOfRace
  part of `crashed_ducks_the_engine_and_returns`. Not heard.

## 14. Kick-ups (F498)

20 October 2026, Claude Code. Static: 4443D0 (Ghidra `local/gtfix/decomp/coll3/44465e.c.txt`),
44F330 (W+16C), docs/TYRE_AUDIO_RESEARCH.md §1–4; data dumped to worktree `local/kick/`
(`mat.tsv` audioMaterials, `iv.tsv` ImpactVarieties, `ci.tsv` CollisionInfos). GRID was not
launched.

**Recipe [O]** (player only, per wheel and frame, after skid/scrub):
- skipped without a kick-up ImpactVariety (W+178, set from the preset on a material change);
- v = |W+150| (car speed); surface = 10·kickupMultiplier of the current AudioMaterial when
  the wheel's raw token (wheel+C8) is non-zero, else 1;
- W+1B8 counts down; below 1 the scale W+1BC = 0.005·(rand % 200) and the counter
  60 + rand % 180 are redrawn;
- p = W+16C · 0.05v · surface · scale, where W+16C is reset to 1 each frame and 44F330 adds
  20·peel² with the wobbled peel inside its active branch (44FD88..44FDA5);
- if rand % 100 < (int)p: x = 0.1·(rand % 10); nothing below the first CollisionInfo's minVel,
  else the first, second or third whose range holds x; 435EA0 with the cooldown flag 0, so only
  the −42 dB gate; group W+84 (Wheels 6), position W+1A0.

**Data [O].** Every preset names `Kickup` (KickupSmall 0.01–9.42 −8..−3 dB, Med, Big) except
`grass` (`GrassKik`, whose first child is GrassKikCrunch 0.01–15.65 −10..−7 dB). With
x ≤ 0.9 only the first info plays, at about −8 dB. Multipliers: TARMAC 0.043, SMOOTHDRYTAR
0.040, GRASS 3, GRAVEL and GRAVELTRAP 6, METAL 0.001; TARMAC_SPARK spells the attribute
`KickupMultiplier`, which the loader does not read. Variety preset `kickup` 10/20 m.

**Consequence.** On gravel at 50 m/s p = 150·scale, so a kick-up starts most frames. On
tarmac p ≈ 1.1·scale, and int(p) is 1 only for the top scales: rare single ticks. Airborne the
last surface's variety still plays with surface factor 1.

**Port.** `tyre_audio`:
- `Bank::kick` (preset ImpactVariety + material multiplier; an absent multiplier is 0 [I]);
- `Driver::kick_up` on the wheel's own draw sequence, once per vehicle tick [I: the original
  runs per frame];
- a sixth per-wheel voice `KICK` that the mixer plays once from its start at the level fixed
  then;
- `bus_levels` puts it on Wheels with the kickup distances.

The player's tyre source is centred (§12), so kick-ups are too. Tests:
`kick_ups_follow_4443d0_and_play_once` and the asset checks in
`source_launch_peels_then_rolls_reproducibly`. Not heard.

## 15. Landing (F502)

20 October 2026, Claude Code. Static: 455FA0 (Ghidra `local/gtfix/decomp/wind3/455FA0.c.txt`), its caller
457BE0 (458C74), 410850, 990FC0, constants D85A50 and CB0DE4; carBot curves in worktree `local/kick/ci.tsv`.
GRID was not launched.

- [O] 457BE0 sets +A5EB = 410850(): airborne when no wheel record has a contact (wheel+C0 == 0
  for every wheel; 990FC0).
- [O] 455FA0, per frame (skipped when the car's +20 → +6C is 3):
  - airborne: when +A4B0 == 0 it restarts the timer +A4B8 and sets +A4B0 = 0.01 (CB0DE4);
    otherwise +A4B0 = the timer's elapsed seconds. With +A614 or +A618 above 0.5 it also
    calls 454560, the tumble loop (§17.3);
  - grounded: a positive +A4B0 goes to 4535A0(PrimaryBot, x = +A4B0, position), then
    +A4B0 = 0. The position is the car origin for the player (Car listener) and the pose
    position for AI cars.
- [O] 4559C0 zeroes +A4B0 on side and roof contacts, so a scrape in the air restarts the
  airtime.
- [O] PrimaryBot: carBotSoft 0.175–0.37 s (−4.5..0 dB), Med 0.37–0.57 s (−3..0), Hard 0.57–2 s
  (−3..0); varieties carLand*. Below 0.175 s nothing plays. As a 4535A0 call, a player landing
  after more than 0.57 s also asks for Crashed (§13.1), and the per-variety cooldown applies.
- Port: `collision_audio::airborne` and `Listener::landing` once per vehicle tick (the clock
  advances by the tick, [I] for the original's frame timer); the app's collision tick and
  `grid-opponent-race`'s trace call it after the contacts. Tests: the landing part of
  `shipped_collision_data_and_listener`. Not heard.

## 16. Yaw and pitch displacement (F504)

20 October 2026, Claude Code. Static: 4108B0 (from 457BE0), 4486E0 (Ghidra `local/gtfix/decomp/wind3/4486E0.c.txt`,
called at 458C84 for the player only), A69820; Yaw/Pitch curves in worktree `local/kick/ci.tsv`. GRID was not launched.

- [O] 4108B0, per frame: ω = A69820() = the physical body's +0x210, its world angular velocity.
  +A614 = |ω.x|, +A618 = |ω.z| (455FA0's spinning test). +A610 = |prev.x − ω.x| and
  +A60C = |prev.z − ω.z| against the previous frame's ω (+A2E0), which is then replaced.
- [O] 4486E0: +A60C into the car's ImpactVariety slot 1 (YawImpact) and +A610 into slot 2
  (PitchImpact). For each, when the value exceeds the soft info's minVel, the info whose range
  holds it, else the hard one, goes to 435EA0 with the cooldown on, at +7E0, group +C
  (Displacement 8).
- [O] Curves: Yaw/Pitch Soft 0.25–0.6 (−4..−2.5 dB), Med 0.6–1.5 (−3..−1), Hard 1.5–3 (0 dB).
  Varieties YawSoft…PitchHard in car_collisions.
- Consequence: a jolt that changes the angular velocity by more than 0.25 rad/s between frames
  thumps, for example kerbs, landings and spins. It depends on the frame length, so the port
  runs it per vehicle tick (16 ms, close to 60 fps) [I, F320 rule].
- Port: `collision_audio::angular_velocity` and `Listener::displacement` (the player only, at
  the car). Called by the app's collision tick and by `grid-opponent-race`'s trace. Test: the
  displacement part of `shipped_collision_data_and_listener`. Not heard.

## 17. Part sounds and the car-audio groups (separation ported)

20 October 2026, Claude Code. Static: 43B1F0 (car-audio constructor), 458EE0..458F1C, 43D850,
43BB10, 43BF50, 9FFE7D..A00123. GRID was not launched.

- [O] Group slots set by 43B1F0 (+0..+18): player 4 Panel Coll, 2 Turbo, 9 Other Mech,
  8 Displacement, 1 Engine, 3 Gearbox, 6 Wheels; AI cars 17 (AI) in every slot. 4486E0 uses
  +C (Displacement), 43BB10 +0 (Panel Coll), 43BF50 +18 (Wheels).
- [O] 458EFC registers 43D850 (data: the car-audio object) at body +7BF4/+7BF8. The damage
  code calls it at 9FFEA0 and A00123 with a part index and the part's record (+0x50 / a
  transformed position). 43D850 forwards to 43BB10(part, record).
- [O] 43BB10: if the per-part CollisionInfo at +97BC + 4·part is set, 435EA0 plays it at x = 1.0
  (so at its curve's level for 1.0) at the part position from record +30 (minus the car
  position +A420 for the player, flag +A4D8), with the cooldown on, group slot +0. Otherwise it
  logs an error with the part index. The table's writer is 410350 (§17.3, row 209; the
  earlier "no static writer" came from scans for the table base only).
- [O] 43BF50(pos): slot 9 of the car's ImpactVariety table (+24) at x = |car velocity|
  (+A480), no cooldown, group slot +18 (Wheels). The slot's variety is FlappingWheels (manager
  +0x94). Its only caller is 448BC0, which has no caller and no pointer in the image: dead code in
  the shipped game [D static], so there is nothing to port (row 219).
- Port: the separation, dangling and slam sounds (§17.3, row 312).

### 17.3 Part separation, dangling and slam tables; the glass slots (row 209)

13 December 2026, Claude Code. Static: 410350, 426020, 43B1F0 (43B782, 43B7A8), 43CF10..43D5B6,
43BB10, 43C0C0, 43D850, 43D870, 44D9D0, 44E0E0, 4490A0, 454560, 455FA0 (45603E),
457BE0 (458C09..458C64), 458EFC, 458F17, 9FF4F0 (9FFBF9, 9FFE5C, 9FFEA0, A00123). Scans:
every write or `lea` with a displacement in +0x9700..+0xA2B8 (121 hits), and every
`[[car+0x2C]+0x18]+D` read for the glass slots. GRID was not launched.

- [O] The car-audio object holds three tables of 234 (0xEA) CollisionInfo pointers, one per
  damage part, 0x3A8 bytes apart: +97BC separation, +9B64 dangling, +9F0C slam. 426020 (from
  458F40 at 459079) and the constructor 43B1F0 (at 43B782) zero them. 410350, called by
  43B1F0 at 43B7A8, fills them from the manager's slots through [car+2C]+18 = manager+0x70,
  then zeroes the 0xEA "slam hinge registered" flags at +A4D9. Earlier scans looked only for
  the three table bases and missed it.
- [O] The loader 43CF10 names the slots (manager offset; base+0x70+): YawImpact +74,
  PitchImpact +78, CarScrapeRoof +7C, SuspensionUp +80, SuspensionDown +84, DamageBreak +88,
  DamageGear +8C, DamageEscapeSteam +90, FlappingWheels +94, DamageSuspension +98,
  DamageSteering +9C, then the part infos +A0..+D4 below, RimScraping +D8, RimRolling +DC,
  WindScreenCrack +E0, WindScreenSmash +E4, WindowCrack +E8, WindowSmash +EC,
  HeadLightCrack +F0, HeadLightSmash +F4, WindSlow +F8, WindFast +FC, ParticulateGlass +100
  (looked up by 42D3B0), DummyEngine +104 and DummyExhaust +108 (435FE0), TurboHiss +10C,
  TurboSpindle next. The symbols.tsv name of 43CF10 (HANDBRAKE_ON) does not describe it.
- [O] Table contents (410350):

  | Table | Played by | CollisionInfo (manager slot) | Parts |
  | --- | --- | --- | --- |
  | +97BC separation | 43BB10, through body callback +7BF4 (43D850) | BonnetSeparation (+A0) | 0x0A, 0x60, 0x61 |
  | | | BootSeparation (+A8) | 0x0B, 0x62, 0x63, 0x64 |
  | | | BumperSeparation (+B0) | 0x0C–0x11 |
  | | | WingSeparation (+B8) | 0x54–0x57 |
  | | | DoorSeparation (+C0) | 0x16–0x19 |
  | | | SpoilerSeparation (+C8) | 0x45, 0x46 |
  | | | ExSeparation (+D0) | 0x1F, 0x65, 0x66 |
  | +9B64 dangling | 44D9D0, through body callback +7C04 (44E0E0, registered at 458F17) | BumperDangling (+B4) | 0x0C–0x11 |
  | | | WingDangling (+BC) | 0x54, 0x55, 0x56 (not 0x57) |
  | | | SpoilerDangling (+CC) | 0x45, 0x46 |
  | | | ExDangling (+D4) | 0x65, 0x66 |
  | +9F0C slam | 43C0C0, through the hinge callback 43D870 (registered by 4490A0) | BonnetSlam (+A4) | 0x0A |
  | | | BootSlam (+AC) | 0x0B |
  | | | DoorSlam (+C4) | 0x16–0x19 |

- [O] Triggers in the damage code 9FF4F0: the separation callback at 9FFEA0 when the part's
  byte [esi+4] is set, and at A00123; the dangling callback at 9FFE5C when the part's state
  ([esi−0x1F4]) is neither 4 nor 5 (`seta` at 9FFBF9). 44D9D0 plays the dangling info at
  x = 10·(+A60C + +A610), the frame's |Δω.z| + |Δω.x| (§16). Before that it calls 4490A0(part)
  once per part (flag +A4D9+part), which registers 43D870 on the part's joint
  (`[ecx + (word[+A2B4]·0xEA + part)·8 + 0x420]`, through A69320/A7E200). 43D870 calls 43C0C0,
  which plays the slam info when the joint impulse divided by A69370 reaches info+0x54.
- [O] ParticulateGlass (base+0x90) is read only by 454560 and the frame update 457BE0. It is
  not glass: 455FA0 (landing, §15) calls 454560 while the car is airborne and +A614 (|ω.x|)
  or +A618 (|ω.z|) exceeds 0.5, a tumble. 454560 moves the level +A5E4 toward
  min(0.2·(+A614 + +A618), 1.0): up by 0.025 a frame, otherwise times 0.975. It then starts
  the loop at +A3B4 (44F010, at the cockpit offset +7E0) or updates it (44F160). While the
  loop exists, 457BE0 lowers the level by 0.05 a frame on the ground (+A5EB == 0, level > 0)
  and updates it at that level. Neither stops the voice; 44F160 applies the curve and the
  444280 clamps.
- [O] HeadLightCrack (base+0x80) and HeadLightSmash (base+0x84) have no reader: none in the
  displacement sweep, none among the `[[car+2C]+18]` reads, and 410350 copies only
  base+0x30..+0x64. [I] They are loaded but never played. A computed-offset read is not
  excluded statically.
- Port (row 312, F1455): separation, for every car. When `damage_parts` follows a part to
  Detached (the simulation's 9EC9B0 decision or a forced one), it queues the car, the original
  part id (`speech::part_id`, name table 0xE4EF20) and the part's world centre in
  `collision_sound::PartSeparations`. The next collision tick plays `separation_info(id)` through
  `Listener::separation` at x = 1.0 with the cooldown, Panel Coll for the player and AI otherwise.
  A Flashback's catch-up clears the queue: those parts were heard when they first came off. The
  port has no spoiler and no 0x60..0x64 parts, so those entries are unused; `exhaust_b` (0x22)
  and the mirrors have none, as in the original. [I] The place is the part's bounds centre (the
  car's origin for a part without bounds), not record +0x30. Tests: `a_part_that_comes_off_plays_its_separation_info_once_per_cooldown`, and
  `shipped_collision_data_and_listener` checks that every table info exists.
- The dangling gate [D static]: 9FF4F0 walks the part records (stride 0x2E0 from +0x8F0: id +0x24C,
  state +0x58, body +0x64) and calls +7C04 (44E0E0 → 44D9D0) for each one not in state 4 or 5.
  An attached part has no record: 9DC270 takes a free record (id 0xEA) or adds one (+0x888) only
  when a part leaves state 0, and gives it back when the part returns to state 0. A hinged part
  (state 2) has a body from 9DB0E0. So exactly the hinged parts rattle, every update.
- Slam [D static unless marked]: 44D9D0 also registers the part's joint once (4490A0, flag
  +A4D9 + part: A69320 finds the body's joint, A7E200 stores the callback 43D870). 43D870 passes the
  event's impulse (+0x18) to 43C0C0 when its byte +0x10 is set, and 43C0C0 plays the +9F0C info at
  impulse / mass (A69370) from the info's minVel (+0x54) on, cooldown on. Which joint event sets the
  byte was not found; [I] the hinge reaching its stop.
- Port (row 312, F1698): both, for every car. `damage_parts` queues each hanging part's
  centre and each hit of its swing against a stop in `collision_sound::LooseParts`; the next
  collision tick plays them through `Listener::dangling` (x from `Listener::shaken`) and
  `Listener::slam`. The swing itself is authored, so the slam speed is the speed its stop takes from
  the part's centre, not a joint impulse [I]. Per tick, not per frame [I]. Exhausts 0x1F and 0x22 and
  wing 0x57 have no dangling info, as in the original; the port has no spoiler part. Tests:
  `loose_parts_rattle_when_the_car_is_shaken_and_slam_at_their_stop`,
  `a_swinging_part_reports_the_speed_its_stop_takes`. Not heard. A loose door that falls shut
  after 3 s latches and stops rattling (F1738).
- Port (row 347, F1454): the tumble loop, every car. `Listener::tumble` keeps each car's level
  (454560's steps in the air, 457BE0's −0.05 on the ground, held otherwise), and
  `collision_sound::tick` loops `TUMBLE` (ParticulateGlass) at the carsetup Cockpit offset on
  the car's group (Panel Coll for the player, AI otherwise), from the car's first tumble on, in
  loop slot `TUMBLE_SLOTS + k`. The shipped curve is −48 dB at level 0 and −6 dB at 1, pitch 1, so
  the never-stopped voice is silent at rest. Below `QUIETEST` (−42 dB) the port holds no pool
  channel [I]. Per tick, not per frame [I]. Tests: `a_tumbling_car_raises_its_loop_and_the_ground_lowers_it`;
  `shipped_collision_data_and_listener` checks the curve. Not heard.
- **The loops in a replay (row 348) [D].** The original runs 457BE0 in a replay too: the audio
  manager's task has scheduler mask 0x3F, and the replayed vehicle carries every input it reads
  (REPLAY.md §2.7). So every replayed car tumbles and lands, and the player's suspension,
  engine, brake and steering damage sounds play. Only the scrape is silent: its envelope is
  written by the contact callbacks, and the physics tasks have mask 2 (race), so a replay makes
  no contacts. Port: `collision_sound::ReplayLoops` steps the same `Listener::tumble` and
  `damage_audio::Damage` on the recorded cars, once per crossed vehicle tick, from its own state
  (the paused race keeps its own); several ticks crossed in one frame step through interpolated
  inputs (`damage_audio::Input::toward`). The levels follow the replay level every frame. The
  landing keeps coming from the recorded one-shots. A jump of the replay starts the loops again.
- Row 209 keeps the headlight check.

### 17.1 The 42D580 queue is network replication (F505)

Static: 435B20 (435C5F..435E97), 42D580, 436300, 45DA40..45DB9F. GRID was not launched.

- [O] 435B20 always plays the one-shot locally through 421B70 (bank index from 412E50). After
  that it calls 42D580 only while the audio manager's role word (+24 → +24) is 0 and its
  own argument +30 is 0. 42D580 refuses when the role is non-zero, the group is 16 (HUD), the
  counter +5B4C has reached 15, or the mix mode is Paused. Otherwise it posts a "game
  broadcaster" message (CB31C0) and adds 1 to +5B4C.
- [O] +5B4C is written in only two places: set to 0 in the manager's constructor (45DA46)
  and incremented at 42D627. The counter never goes back down.
- [O] 436300, the "game broadcaster" handler registered at 45DB99, plays a received message
  only when the role is 1, and only then applies its Crashed flag (+24).
- [I] Interpretation: the role is the network side (0 sends, 1 receives) of a replication of
  one-shots to other machines; in an offline race nothing is received.
- Consequence for the port: the cap of 15 and the 436300 Crashed path do not limit or change
  what an offline player hears. Nothing to port. The FIDELITY_BACKLOG note about the cap is
  closed.
- [O] F803 (static): the replay's collision channel (0x68A250, replay +0x2234) subscribes to
  the same message, `BroadcastMessage_AudioCollsion`, records it per frame (0x68A580) and on
  playback re-dispatches it to the subscribers (0x694190 → 0x693080), so 436300 receives the
  recorded messages again (docs/REPLAY.md §2.7). The role is `[[x+0x21DC]+0x1C]+0x24` (stored
  by the manager's constructor 0x45D870 from speech_new 0x466BA0); its writer was not traced.
- [I] So the posts also feed the replay, and role 1 may be the replay's playback side rather
  than (or as well as) a network receiver; whether the original sounds them on playback is
  capture-only. The live race is unchanged: the one-shot plays locally through 421B70. The
  port records every one-shot (no cap) and plays them back in a replay (REPLAY.md §3.2).

### 17.2 Window glass (F511)

Static: 43C0C0, 43C250, 43C2B0, 43CE90, 43CF10..43D5A0 (loader), 448F75, 4486E0, 41DC90,
4109F0, 9E9B03..9E9BF8, 435EA0; `CollisionInfos.bin`. GRID was not launched.

- [O] The car-audio manager's loader (43CF10, called at 459448) names its CollisionInfos and
  ImpactVarieties in order from manager +0x74: YawImpact, PitchImpact, CarScrapeRoof, …,
  then +0xE0 WindScreenCrack, +0xE4 WindScreenSmash, +0xE8 WindowCrack, +0xEC WindowSmash,
  +0xF0 HeadLightCrack, +0xF4 HeadLightSmash, +0xF8 WindSlow, +0xFC WindFast,
  +0x100 ParticulateGlass. A car reads them through [car +0x2C] +0x18 = manager +0x70
  (4486E0 reads YawImpact at +4).
- [O] 43CE90 is registered at 448F75 for the "game broadcaster" messages. It finds the car by
  the message's +4 handle, and then:
  - type 1 (+0x10) calls 43C250(part +8): WindScreenCrack for part 0x51, else WindowCrack;
  - type 2 calls 43C2B0(part): it first sets a per-window flag (4109F0, car +A5D8..+A5DD),
    then plays WindScreenSmash for 0x51, else WindowSmash.

  Both play at x = 1.0, with the cooldown off, on group slot +0 (Panel Coll for the player,
  AI for others).
- [O] The window parts are 0x4E..0x53 (the damage code tests 0x4F..0x53 for state 2 at 9E9B06).
  41DC90 places each one from the car's axes: z·a + x·b + 0.5·y, plus the car position unless
  the car is the player (whose sounds are car-relative). The (a, b) pairs are:

  | Part | (a, b) |
  | --- | --- |
  | 0x4E | (−1, 0) |
  | 0x4F | (−1, −1) |
  | 0x50 | (−1, 1) |
  | 0x51 | (1, 0) |
  | 0x52 | (1, −1) |
  | 0x53 | (1, 1) |

  This is the port's WINDOWS order (b, bl, br, f, fl, fr), so 0x51 is window_f, as
  MECHANICAL_DAMAGE.md already had for 9E99B0.
- [O] All four infos use the cracksmash preset: minVel = maxVel = 1, −7 dB, pitch 0.95–1.1.
  For minVel = maxVel, 435EA0 sets t = 0 while x ≤ maxVel (435EEF), so the windows play at
  −7 dB, pitch 0.95. The port's curve used t = 1 for an empty range and is corrected.
- [I] The sender of the type 1/2 messages was not found. Type 1 is taken as "the window cracked"
  and type 2 as "it smashed", by the info names and by 9D12B0's states 1 and 3. The port
  plays one sound per rise of its window state. A window that goes straight from intact to
  smashed plays only the smash.
- Not ported: WindSlow/WindFast (§7: never started). HeadLightCrack/Smash have no reader (§17.3).

## 18. Engine banks of every raceable car (F519)

- [O] Before F519, eleven raceable cars' banks failed to load (`grid_tools::engine_audio_continuous::Bank::load`), and grid-app then installed no engine sound for the whole field:
  - `unsupported engine curve extent/range`: dbr (Aston Martin DBR9) and esp (Audi R8). Their idle `RevsFromTime` curves start at 1.0058 and 1.0293; the port required [0, 1].
  - `continuous setup/PCM rate or extent mismatch`: sal, lam, spk, lc7, 390, je4, cha, vip, zon. One idle or throttle recording is one frame shorter than carsetup's frame count (eng_sal throttle: 454,681 PCM frames, carsetup 454,682).
- Reader change:
  - Curve values are accepted in [0, 2] (`engine_audio::CURVE_MAX`), in the INI reader and in the controller, scheduler and pair-restart input checks. [I] The original reads the curves as written; the played pitch is clamped by the voice setter 42C150 to [0.5, 2] (§F516), so a curve slightly above 1 only shifts a lookup.
  - A recording one frame shorter than carsetup is accepted. The controller's length (0x2C0) is the PCM's own, so the cursor stops at the last real sample. [I] One frame at 32 kHz is inaudible either way.
- Isolation (grid-app `engine_sound`):
  - `load_banks` loads one bank per field model; a failure logs `engine_audio version=2 event=bank_failed car=<stem> error="..."` and leaves that model `None`. Only that car is silent: the player's source is spawned only with a bank, and opponents without one are skipped.
  - Each opponent's decoder has its own failure flag. Its mixer goes silent until the next reset and the update logs `engine_audio version=2 event=decoder_failed car=<index> muted=car_only`; only the player's failure still mutes the engine mix.
- Tests: `every_loadable_engine_runs_through_the_start` loads every `series::RACEABLE` car and stk and panics on any load failure; `engine_sound::tests::a_failed_bank_silences_only_its_car` loads lac, a non-existent model and bmw, and checks the spawned sources.

## 19. Opponent mix confirmed offline (F527)

20 October 2026, Claude Code (task 10, item §3.5 of the car-series hand-off). Headless, no audio device;
GRID was not launched. Evidence (ignored): kind-pike worktree `local/mix19/test.log`.

**Test.** `race_start_audio_mix_is_audible` (grid-app main.rs, `race_start_mix`) now adds an opponent
of the same model 3 m beside the player. Its engine voice (`engine_sound::TestVoice`, the same
`EngineSource` decoder as in the app) gets the player's control on every vehicle tick, the AI group
level from the live `AudioMode` (`engine_sound::bus_levels`, group 17, 3 m → 0 dB distance term), and
the pan of a car 3 m to the side heard from the chase_close camera ((0, 1.72, −4.74) in the car; azimuth
32°, `pan_gains`). So the two voices differ only by what the mix gives them.

**Group levels [V against the table].** Chase, PC, both cars:
- last countdown tick (StartLine after its 1.5 s fade): player Engine −14, Exhaust −7; opponent −12 on
  both layers;
- end of the run (Normal): player −14 / −7; opponent −9 / −9.
The test fails if any of these is off by 0.05 dB.

**As heard [O, port].** Opponent against the player's own engine, in dB (power of both channels; left;
right, the near side):

| car | window | power | left | right |
|---|---|---|---|---|
| BMW | countdown, full throttle (StartLine) | −3.03 | −6.36 | −1.17 |
| BMW | after GO + 0.5 s, full throttle (Normal) | +0.28 | −3.04 | +2.14 |
| Lacetti | countdown (StartLine) | −5.82 | −9.14 | −3.96 |
| Lacetti | after GO (Normal) | −1.84 | −5.17 | +0.02 |

The difference between the cars comes from the engine/exhaust balance of each bank: the player's
exhaust layer is 2 dB over the opponent's and its engine layer 5 dB under.

**Distance.** The player's emitters are measured from the camera in the port, the Car listener at the
car in the original (§12). It makes no audible difference: the Engine/Exhaust law (10/175 m, exponent 2)
gives −48·((d−10)/165)² dB, so the EngineBay emitter 4 m ahead of the car seen from chase_far
(about 11.3 m away with the full 2 m tilt fall-back) is at −0.003 dB.

**Conclusion [I].** The port plays the original's table. With it, a car of the same model beside
the player is about as loud as the player's own car after the start, and up to 2 dB louder in the
near ear; on the grid it is 3–6 dB quieter. The owner's "an opponent sometimes sounds louder than
my car" is the table, not a port error. Not checked against the original's output (that needs a
live reading, §11).

## 20. Gear shifts in 451770 (F528)

20 October 2026, Claude Code (task 10, item §3.3, first part). Static: Ghidra 12.1.4 headless
(`local/gtfix/decomp/gear1`–`gear3`: 451770 and its helpers), Capstone 5.0.6 on
`local/compatibility/grid-unpacked.exe` (0x410000–0x460000). GRID was not launched. Render evidence
(ignored): kind-pike worktree `local/shift/`.

**Layout [O].** The engine-audio controller is the car-audio object +0x8660 (42F770: `lea ecx,
[esi+0x8660]`); its property pointer +0x118 is the car-audio object +0x1190. The `[Physics]` loader
423BD6 reads the keys in file order through 416040, a case-insensitive prefix match (`_stricmp`).
So the 11 files that spell `fGearupShiftTime` (390, 787, b05, b06, c65, cre, df3, fmj, je4, lc7,
r10; value 0.03) are read. Fields used by the shift code:

| key | controller | property |
|---|---|---|
| fGearUpShiftTime | +0x80 | |
| GearUpMixTime, GearUpMixMinIdle | +0x84, +0x88 | |
| fUpshiftEffectFadeIn/Out | +0x8C, +0x90 | |
| fGearDownShiftTime, fGearDownEffectTime | +0x94, +0x98 | |
| fGearDownMinLoad, fGearDownMinThrottle | +0x9C, +0xA0 | |
| GearUpMixVolMult, GearUpWobbleLevel, FadeOutTime, Rate | | +0x7D1C, +0x7D20, +0x7D24, +0x7D28 |
| fGearDownWobbleLoudness, Rate, Length | | +0x7D34, +0x7D38, +0x7D3C |
| fUpWobbleStartDelay, fDownWobbleStartDelay | | +0x7D40, +0x7D44 |
| fWobbleRandomDown, fWobbleRandomUp | | +0x7D48, +0x7D4C |

Property +0x7D18 (car-audio +0x8EA8) is the "random" of the wobble. 42F770 sets it to 1.0 and no
other instruction in the image writes it, so (2r − 1) = 1 and the random terms are fixed: ×1.75
with the shipped 75 %.

**451770 order [O].** 422A40 (RPM map, C8 = +0x48); +0xC and +8 += |dt|; 414750; 4148A0; 414970;
the upshift-mix envelope (+0x10, +0xB8); 451580; 422CA0; 4150D0; 414C70; 436640; 451260; 422F60;
4152A0; 4371C0.

**414750, the gear change [O].** Gear = vehicle +0x196C (0 neutral, 1.. forward, 9 reverse). Every
frame +0 (the scale of the physical RPM ratio in 422A40) recovers by 0.003, up to 1. On a change:
- +0x314 (wobble loudness) = fGearDownWobbleLoudness · clamp(1 − gear/6, 0, 1). Until the first
  change it is GearUpWobbleLevel (constructor);
- up (new > old): +0 = (rand % 1000) · 0.00005 + 0.95, an RPM dip of up to 5 %; down: +0 = 1;
- the shift counts unless it is between two of {neutral, first, reverse}. Then +4 = up, +0xC = 0
  (time since the shift), and for the player (+0x110 +0x6C = 0) +0x310 = 1.

**451580 [O].** +0x1A0 = clamp(0.9 · +0x1A0, −1, 1). During an upshift, for fGearUpShiftTime, 0.5 is
then subtracted (down to −1.5); during a downshift, for fGearDownShiftTime, 0.1 is added. 42DE60
adds it to the load crossfade phase ((2·throttle − 1) + offset + 1)/2, clamped. So an upshift
crossfades to the off-load recordings for 0.13 s (Lacetti), and a downshift leans on-load.
- The RPM blend of +0x48 with the held +0x58 (t² up, t down) only reaches 414C70/451260, not the
  pitch: C8 was published before it.
- +0x19C is only decayed and never read.
- At the end of a player upshift, 4511E0 plays the car-audio variety table entry +0xB4 at the +0x100
  emitter: the gear clunk. Not ported; it needs the mec bank.

**4150D0, the wobble [O].** +0x2F8 multiplies every voice pitch in 42DE60. With t = +0xC:
- up: after fUpWobbleStartDelay, for t' < GearUpWobbleFadeOutTime:
  1 + sin(1.75 · GearUpWobbleRate · t' · 2π) · (1 − t'/FadeOut) · +0x314;
- down: after fDownWobbleStartDelay, for t' < fGearDownWobbleLength:
  1 + sin(fGearDownWobbleRate · t' · 2π) · 1.75 · (1 − t'/Length) · +0x314.

BF4E44 is the CRT SSE2 sine (a tiny argument returns itself). +0x2F4 (GearUpMixVolMult during
GearUpMixTime) is written and never read. GearUpWobbleLevel only seeds +0x314.

**Port.**
- `grid_tools::engine_audio_shift` (`Settings::read`, `Shift::frame`) runs 414750, 451580's +0x1A0
  and 4150D0 after `engine_audio_control::update` in the continuous mixer. It writes +0, +0x1A0 and
  +0x2F8 for the publication.
- `Control` carries the gear (bits 25–28). The 42DE60 domain check allows |+0x1A0| ≤ 1.5.
- [I]: the dip's random sequence (xorshift instead of A682A0); the constructor state again after a
  reset (so a start counts neutral → gear); one frame per 16 ms block.

**Not ported.**
- the upshift-mix envelope +0xB8 (it caps 414C70's load +0x44, which the port does not compute);
- the rev limiter (414970, +0xB4);
- the clunk (4511E0) and the backfire (451260);
- 436640. 422F60 needs no port: nothing reads its outputs +0x2FC and +0x300 [D].

422CA0, 414C70 and the RPM blend of 451580 are ported since §54.

**Render [O, port].** Test `an_upshift_changes_the_lacetti_only_from_the_shift`: Lacetti, full
throttle, second gear at 0.7 of maximum RPM for 1 s, then third at 0.55, against a held second.
- The samples are equal up to the shift.
- Afterwards the RMS falls from 0.133 to 0.075 for 50–150 ms (the off-load crossfade).
- The dominant frequency moves 195 → 160 Hz, with a swing of 155–166 Hz between about 170 and
  300 ms (the wobble: 8.75 Hz, ±10 % in third).
- `local/shift/lacetti-{held,upshift}.wav` (sha256 5b7ad9ca…7704, ff14eac2…0b02).

Not compared with the original.

## 21. Car listener, clunk, backfire and whine wiring (research, F529)

20 October 2026, Claude Code (task 10, rest of §3.3 and input for §3.4). Static only: Ghidra
(`local/gtfix/decomp/gear4`, `gear5`, `lis1`), Capstone, decoded `audioVarieties` and
`carsetup.bin` (`local/gear/carsetup.tsv`). GRID was not launched. Nothing ported here.

**Car listener 43F7A0 [O unless marked].** It runs for the player vehicle (manager +0x34D88 → +0x24).
- Inputs:
  - the car pose (body +0x1D0) and velocity (body +0x220);
  - the camera rows and position (written by 412100, one call behind);
  - the camera displacement per frame (kept only below 8 m, CB0C44, as a teleport guard).
- With d = camera − car, the published position is car-relative and never the absolute camera:
  - views [+0x1724] 3/4, with +0x34D60 clear and [+0x16F8] ≠ 6: 0.25·d with the camera's
    orientation;
  - view 2: t = clamp((θ − π/6)·3/π, 0, 1), with θ the angle between the camera and car forward
    vectors. Orientation = slerp(car, camera, t). Position = virt + t·(d − virt), where virt is
    the point at d's height and horizontal distance straight behind the car;
  - otherwise: d with the camera's orientation.
- Velocity: the camera's displacement / dt (views 2–4), else the car's velocity. There is no
  smoothing state.
- [I] The value of +0x1724 is a view index whose mapping to chase, bonnet, bumper and head-cam is
  not tied down. 3/4 look like the interior views, 2 the chase.
- [I] The car's own emitters are then placed relative to the car origin.
- The listener 2 sibling 43F570 uses the camera position, plus 0.25·d in views 3/4.

Consequences for the port [I]:
- At the default branch the port's "player emitters measured from the camera" are the same
  distances.
- In view 2 the distance from the car is kept (|virt| = |d|), and the orientation follows the car
  until the camera is turned more than 30° from it. The port pans the player's sounds by the
  camera's orientation (§12), which matches only while t = 1.

**Clunk (GearClucks, 4511E0).**
- [O] At the end of a player upshift, GearClucks plays clunk1–3 at the GearBox emitter. The
  emitter is (0, 0, 4) in every one of the 45 cars, on group +0x120 (Gearbox 3 for the player).
  The preset GearStick is min 3.5 / max 4.0 m.
- [I] Heard from the Car listener:
  - chase views: d is the camera offset (5–7 m behind), so the gearbox is 9–11 m away: silent;
  - views 3/4 at 0.25·d: bumper (0, 0.73, 1.77) gives 3.56 m, −0.7 dB; bonnet (0, 1.11, 0.86)
    gives 3.8 m, −17 dB; head-cam (0.36, 1.10, −0.19) gives 4.06 m, silent.
  So the shipped clunk is an interior/bumper-view sound, which depends on the unresolved view
  mapping.

**Backfire (Detonations, 451260).** [O] detloop1–3 at the Exhaust emitter, preset ExhaustDet
10/40 m. It triggers when any of these holds:
- the throttle drop per frame +0x304 ≤ −0.25 while +0x20 > 0.25;
- within 0.2 s after an upshift;
- the rev limiter is active (+0xD0).

It then repeats on a random timer, (rand % 300)·0.01 + 0.1 s, with a chance that falls as the
timer runs over. Each start also sets vehicle +0x21DC = 8, and 0xB at the end: the exhaust flame (§58).
Its inputs need 4148A0 (+0x304 from the applied throttle, vehicle +0xE1C) and 414970.

**Load path inputs [O].** 009961D0(1) is vehicle +0xE1C, the applied throttle. It is the input of
4148A0 (+0xB0, +0x24, +0x304) and 422CA0 (+0xCC smoothing). 422CA0's neutral-gear and off-throttle
targets read +0x3C, which 414C70 writes, so a faithful +0xCC needs 414C70 ported too.

**Whine.**
- [O] carsetup.bin `GearPresets`, read by 4265D0 into +0x268 + 4·preset:
  - holden (mec_ply), truck (mec_dbr), andy (mec_r10), staff (mec_s15);
  - each has Gear1..6 (truck 8) with a sample (01_gear…), basePitch and maxPitch;
  - each car names a `GearPreset`.
- [O] gear.ini `[GearWhine]` (42F880) stores six floats at car-audio +0xD10…+0xD3C. The five
  `GearWhineVolume*` keys are read and discarded. The `Gearwhine` AudioVariety has no samples
  (preset 6/10 m).
- [O] No float read of +0xD10…+0xD3C was found in 0x410000–0x460000.
- Whether the whine plays at all is not established. Next: the readers of +0x268 (the preset
  table) and of the variety table entry +0xB0.

**Turbo.**
- [O] carsetup `Turbo` Spidle (basePitch 0.75, gradient 1.5) and Hiss (1.0, 0.0) are identical for
  all 45 cars; readers 41EC91…41ED1B and 4273A1…42742B.
- [O] The varieties are TurboHiss and TurboSpindle (loops, 6/20 m), TurboDump (dump1–2, 6/60 m)
  and TurboPip (pip1–2, 5/20 m).
- The update that plays them is not traced.

## 22. Gear clunk ported; car mec banks; the whine plays (F572)

26 October 2026, Claude Code (car-series, owner task "port the engine sounds of F529", item 1;
findings for items 3 and 4). Static: `tools/re/grid_re.py` dis/decompile (cache
`local/re-cache`), Capstone displacement scans; offline renders. GRID was not launched.

**View mapping of 43F7A0 [O].** 4139F0 stores the audio camera at group-mix +0xC1C and reads the
mix mode at +0xBF0; the group mix sits at manager +0xB08, so 43F7A0's [+0x1724] is the audio
camera (§13: Internal 0, Bonnet 1, Chase 2, Detached 3, DetachedMultiCar 4) and [+0x16F8] the mix
mode (6 = EndOfRace). 454C39 forces camera 3 while +0x34D60 is set. So:
- Chase: the slerp branch (§21);
- Detached/DetachedMultiCar (trackside), not EndOfRace and +0x34D60 clear: 0.25·d;
- Internal and Bonnet (head-cam, bumper, bonnet), and EndOfRace: d, the camera relative to the car.

This corrects §21's [I] reading of views 3/4 as interior views. For the player's mounted and head
views the original's emitter distances equal the port's camera-to-emitter distances.

**Clunk audibility [O from data].** GearBox (0, 0, 4), GearStick 3.5/4 m, curve GearClucks 0 dB /
pitch 1 at x = 1: Lacetti bumper (0, 0.73, 1.77) 2.35 m → 0 dB; bonnet (0, 1.11, 0.86) 3.33 m →
0 dB; head-cam (0.36, 1.10, −0.19) 4.35 m → silent; chase 9–11 m → silent. The level is the
Gearbox group (Normal/Bonnet/PC −18 dB in `GroupModeVolumes`).

**Trigger [O].** 451580 (after the 451580 load offset): while +4 (up) is set and +0xC ≥
fGearUpShiftTime (+0x80), if +0x310 is set it calls 4511E0 and clears +0x310. 414750 sets +0x310
on every counted change of the player. So one clunk per counted upshift, on the first frame past
fGearUpShiftTime (Lacetti 0.13 s: the 9th frame).

**Which bank [O].** 4511E0 passes `[[car-audio +0x128] +0x2C] +0x14` as 44F010's last argument;
44F010 hands it to 435940 as the bank, and 435940 uses the variety's own bank (412E50 on the
template `mec_dbr`) only when it is −1. The +0x2C object is the car record built by 41E1A0 in the
carsetup loader 41E2E0:
- +0x10 engine bank, +0x14 mech bank: the backend's id (vtable +0x38, 41E747/41E785) of the car's
  `EngineBank`/`MechBank` names ("bad Engine/Mech bank" messages 41E7CE, 41E817);
- +0x18 the variety table (manager +0x70);
- +0x20 the car's GearPreset (410C00 finds it by name, 41E684).

So every car plays its own `mec_*` bank. The 45 banks differ: the GearClucks samples come in at
least eight sets (lengths 7270–20020 frames at 40 kHz, `local/mech/test1.log`). All banks hold
the same 22 sample names, so the template's names resolve in each.

**Port.**
- `grid_tools::mech_audio`: the six CollisionInfos with their varieties' samples (resolved by name
  in the car's mec bank) and preset distances; `Voices` plays one-shots (44F010, one handle per
  info) at curve level + group + A23B70 distance, pitch from the curve; 413B80 pick without repeat
  [I: RNG].
- `engine_audio_shift::Effects.clunk`: the 451580 trigger above. The continuous mixer starts
  GearClucks at x = 1 when it fires and the mixer has mechanical voices.
- grid-app: only the player's decoder gets voices (`EngineBank::mech`, loaded from its carsetup
  MechBank). Levels per frame: Gearbox group (mode, audio camera, Effects Volume trim) and the
  GearBox emitter's distance from the listener. Mono, centred like the engine (§12) [I: the
  original positions it at the gearbox].
- Fix: grid-app's decoder copied only rpm and throttle from each tick's control, not the gear, so
  F528's shift effects never played in the game (the offline tests drove the mixer directly). The
  decoder test now checks the gear.

**Render [port, offline].** `GRID_ENGINE_AUDIO_TRACE` (new in grid-opponent-race, output
unchanged) records car 0's engine-audio control per tick; the probe `grid-mech-audio` replays it
through the mixer at the Lacetti's bumper view (Normal mode, Bonnet camera: engine −8 dB, exhaust
−14 dB, Gearbox −18 dB). Solo Lacetti, Donington route_0, 5600 ticks (lap 86.8 s): 20 counted
upshifts, each with a clunk 9 blocks after the change, about 0.27 s long, difference RMS
0.034–0.038 against an engine RMS of 0.08–0.14 in the same window (`local/mech/render-01/`).
The AI lap stays below 0.93 of the maximum RPM, so it never reaches the limiter.

**The whine plays [O].** This answers §21's open question:
- 457BE0 calls 4518E0 for every car (player and AI) after 451770, on the object at car-audio
  +0x84C.
- 4518E0 first starts the voice +0x850 (437A20: preset Gear1 sample from bank record +0x14), then
  each frame:
  - 416820: wheel speeds → speed (+0x1C, smoothed 0.1), mph (+0x20, 0..200); −0.125 on +0x54 per
    wheel off the ground;
  - 4169A0: two 128-entry tables of the object [+0xC] (+0x104, +0x304) over its period +0x100 →
    +0x44/+0x48;
  - 4378A0: on a gear change 4377F0 restarts the voice with the preset entry (gear − 1)·12 + 8;
    after an upshift a decaying sine on the pitch (+0x50) from [+0xC] +0x520…+0x534;
  - 4166E0: +0x4C from [+0xC] +0x514/+0x538/+0x53C and the damage term vehicle +0x185C;
  - below 10 mph +0x54 scales down; then 44BAD0.
- 44BAD0: neutral → −48 dB. Otherwise pitch = lerp(preset basePitch, maxPitch) over the wheel
  speed between the gear's ratios (vehicle +0x191C/+0x1944/+0x18F0/+0x18F4/+0x1918), times +0x50
  and a load term; volume = lin2db(+0x54 · load term · the Gearwhine CollisionInfo over mph 5–50)
  + vehicle +0x185C − 1 + record +0xC8 (the car's gear VolumeTrim); Min/MaxDistance from the
  Gearwhine preset (6/10 m).
- So the earlier scan was wrong: the variety table entry +0xB0 is read (44BBxx), through a register
  the scan did not follow. gear.ini `[GearWhine]` at car-audio +0xD10… is still unread; the
  parameters 44BAD0 uses live in the [+0xC] object, whose loader is not traced yet.
- Not ported yet: it needs the [+0xC] loader, the wheel and gear-ratio inputs and the AI group.

**Turbo [O, static].** 457BE0 calls 44D840 only while car-audio +0xA4D8 is set: 43B1F0's sixth
argument, `[car +0x6C] == 0`, the player. 44D840 runs the turbo model 416BC0 on the object at
car-audio +0x800, then one-shots TurboDump (+0x819) and TurboPip (+0x818) and the loops Spindle
(44D560, voice +0xA39C) and Hiss (44D6D0, +0xA3A0), all at the EngineBay emitter. Port pending.

## 23. Backfire, turbo and the load path ported (F575)

26 October 2026, Claude Code (car-series, owner task items 2 and 4). Static (`tools/re/grid_re.py`,
Capstone on the unpacked image) and offline renders; GRID was not launched.

**Correction of §20–§22 [O].** 43C6D7 calls the [GearWhine]/[Envelope] loader 4376B0 → 42F880
with `this` = car-audio +0x8B0, and 43C6F1 stores car-audio +0x8F10 at +0xA494. So the engine
controller is car-audio +0x8F10 (+0x8B0 + 0x8660), and the "car-audio" offsets of §20–§22 that came
from 42F770/42F880 (+0x8660, +0x1190, +0xD10…) are relative to +0x8B0. The [GearWhine] floats sit
at car-audio +0x15C0…, which is the whine object's [+0xC] (+0x10B0, 416A70) +0x510…: the whine
reads them (4166E0, 4378A0, 4518E0). 423600 loads the whine's `[Envelope]` (Length +0x100,
Volume +0x104, Pitch +0x304, 128 entries each) into +0x10B0.

**4148A0 [O].** With a = 9961D0(1), the applied throttle (vehicle +0xE1C): +0xB0 = a; +0x304 =
a − +0x308; +0x308 = a; +0x24 = (1 − dt)·+0x24 + a·dt. When +0x24 > 0.55 and a < 0.1: +0x28 =
max(+0x28, +0x6C · clamp((+0x24 − 0.55)·2.857) · 0.1) and +0x24 = a. +0x6C is 1.0 (reset 422470,
4224CF).

**The burble in 422A40 [O].** After the smoothing: if +0x28 > 0, b = sin(+0x2C · 125.68) · +0x28
(BF4E44 on the float product), the RPM before the idle remap gains b, +0xBC = b (b − (+0x48 − 1)
when the sum passes 1, which is then clamped to 1), and +0x28 −= 0.25·dt, clamped to 0…999.
451770 adds dt to +0x2C after 422A40. So a lift from full throttle wobbles the RPM at 20 Hz by up
to ±0.1, fading over 0.4 s.

**414970, the limiter [O].** +0x324 += dt. Below +0x38 = 0.99, or in fifth gear and up: +0x64,
+0xD0, +0xB4 = 0. Otherwise +0xD0 = 1, +0xB4 ≤ 0.63, a counter +0xD4 toggles +0x64 every second
frame, and +0xB4 = +0x64 ? +0xB4 + 0.05 : 0; 422A40 subtracts +0xB4 from the remapped RPM. So the
limiter cuts 0, 0.05, 0.1, 0 every four frames. It also drives the exhaust-flame state vehicle
+0x21DC (8 on, 0xB after 0.5 s; not ported).

**451260, the backfire [O].** Player groups (422547): +0x11C Engine, +0x120 Gearbox, +0x124
Exhaust; opponents 17 (AI) for all three. 411120 sets +0x334 on every car but the focused one, so
the focused car plays at x = 1 (−11 dB, pitch 1.1) and the others at x = 0 (−30 dB, pitch 1).
- Start, when the handle +0x21C is free: +0x304 < −0.25 with +0x20 > 0.25, or +0xC < 0.2 after an
  upshift, or the limiter (+0xD0). Detonations (detloop1–3, ExhaustDet 10/40 m) at the Exhaust
  emitter; despite the names the samples carry no loop flag (only turbo_hiss and turbo_spindle
  do), so each start is one pop; active +0x318; timer +0x31C = (rand % 300)·0.01 + 0.1 s.
- While active: past 0.2 s from a shift, a throttle rise of more than 0.25 in a frame, +0x20 ≤
  0.55 or a shift 0.2–0.4 s old stop it (A23350). Else the timer runs down; at 0 the voice stops
  and +0x320 restarts it, timer (rand % 300)·0.01, once the handle is free.
- +0x20 is +0x48 after 414C70 (with a fall limit while vehicle +0x1971 is set).

**The turbo [O].** 44D840 runs only while car-audio +0xA4D8 (the player). Inputs: RPM controller
+0xC8, load +0xB0, and on the frame of a counted shift (+0xC = 0) state 1 (up) or 2 (down); vehicle
+0x1860 zeroes RPM and load. 416BC0 on car-audio +0x800 (constants checked in the disassembly):
- +0x30 demand += (min(2·rpm, 1)·load − demand)·16·dt; a = 0.66·demand, below 0.33 ×5 capped at
  0.33, capped at 0.33 below half RPM; a kick +0x38 (×0.97 a frame, added to a; +0.05 up to 0.75
  only when the load jumps by more than 0.5 from below 0.5);
- flutter phase +0x34 += rpm⁵·load; boost +0x1C = (sin(phase)·0.04·rpm² + a)·4 (published to the
  dashboard);
- upshift: boost ×0.8, level +0x14 ×0.75, Spindle +0 ×0.75, TurboPip (+0x818), demand ×0.05;
  downshift with demand > 0.5, or a throttle drop over 0.25 in a frame with demand > 0.5 and no
  pip: level ×0.75, Spindle ×0.25, boost ×0.6, demand ×0.05, TurboDump (+0x819);
- level += dt·d with d = demand − level, doubled when not positive; Hiss level +0xC = level; Hiss
  pitch +0x10 = +0x48·rpm + +0x44; slow +8 += (demand − slow)·0.5·dt; Spindle pitch +4 =
  +0x40·slow + +0x3C; Spindle level +0 += (load − +0)·dt.
- 43B285 copies the car record's +0x70…+0x7C (carsetup Spidle 0.75/1.5, Hiss 1.0/0.0 in all cars)
  to +0x83C…+0x848.
- 44D840 then: a misfire zeroes +0x830 when rand % 1000 < 100·damage² (engine damage 99A4D0(1));
  TurboDump/TurboPip one-shots at x = 1 with priority +0xA3C4 (= +0xA4D8 ≠ 0: the player 1, other
  cars 0; +0xA3C4 is a voice priority, not a group, §45) at the EngineBay
  emitter; Spindle 44D560 and Hiss 44D6D0 loops (voices +0xA39C/+0xA3A0) at lin2db(level) + the
  CollisionInfo's maximum volume (−12 / −15 dB), pitch +4 / +0x10, TurboLoops 6/20 m, group
  car-audio +4 (Turbo for the player, 43B8E0).

**Port.**
- `grid_tools::engine_audio_load`: `throttle` (4148A0) and `limiter` (414970) on the controller
  bytes; `engine_audio_control::update` plays the burble (the old "+0x28 = 0" domain check is
  gone).
- `Control::throttle` is now the applied throttle (`Control::applied_throttle`, vehicle +0xE1C) for
  the player and the opponents; in the AI lap it equals the driver's throttle at every tick.
- `mech_audio::Backfire` (451260) and `mech_audio::Turbo` (416BC0 and the rest of 44D840) in the
  player's mixer; `Voices` gained loops (the sample's loop flag), caller-set level and pitch
  (435690/444280) and stop (A23350). `Levels` carries four groups.
- Not ported: opponents' backfires (they have no mechanical voices). 422CA0 and 414C70 followed in
  §54, the misfire and vehicle +0x1860 too. +0x21DC is the exhaust flame, a visual effect.

## 24. The gear whine ported (F578)

26 October 2026, Claude Code (car-series, owner task item 3). Static (`tools/re/grid_re.py`
decompile/dis, cache `local/re-cache`) and offline renders; GRID was not launched.

**It plays [O].** §22 established that 457BE0 calls 4518E0 for every car. The rest of the chain,
read in full here:
- 457BE0 passes car-audio +0x7D0 as the position. 451770 (`Effects`) copies the same vector to
  the controller's +0x100, which the clunk (4511E0, `lea edx, [ecx+0x100]`) also uses. So the whine
  sits at the GearBox emitter, (0, 0, 4) in every car. +0xA480 (the velocity) goes to 42C220.
- Group: the voice's +0x18 (416A70): Gearbox (3) for the player, AI (0x11) for the others.
- Distances: the Gearwhine variety's preset, 6/10 m (44BAD0 reads them through the variety table
  +0xB0 → +0x28 → +0x1E0).

**4518E0, per frame [O].** The object is car-audio +0x84C, its block [+0xC] car-audio +0x10B0.
- 437A20, first frame only: starts the voice +0x850 with GearPreset entry 0 (`[record +0x20] +8`,
  bank record +0x14), clears the envelope position +0x50C, the gear +0x504 and the lift timer
  +0x540.
- +0x54 = 1, then 416820:
  - the mean over the driven wheels (+0x18D8, count +0x18F0) of 990FB0·990DB0, i.e. wheel
    +0xE0·+0x104, is smoothed into +0x24 (0.1 a frame);
  - +0x1C follows the old +0x24, also at 0.1 a frame (m/s);
  - +0x20 follows the old +0x1C × 2.2369363 at 0.1 a frame (mph), clamped to 0…200, and is 0
    while vehicle +0x1FA0 (fuel) is 0;
  - each driven wheel without contact (990FD0: wheel +0xC0 = 0) takes 0.125 off +0x54.
- +0x50C += (+0x20 / MPHForNormalEnvelopeRate)·dt, less the envelope Length once it reaches it.
  4169A0 reads Volume and Pitch (128 entries each, linear between neighbours, wrapping) at
  +0x50C / Length into +0x44 and +0x48.
- 4378A0, with g = vehicle +0x196C and t = vehicle +0x1974:
  - +0x50 = 1; in neutral, +0x54 = 0 and nothing else;
  - on a change of gear: +0x508 = (g > +0x504 and g ≠ 9), +0x504 = g, and 4377F0 restarts the
    voice with entry g − 1 (reverse: entry 0);
  - if t ≤ StartDelay or the change was not an upshift, a new random +0x520 = (rand & 0xFF)/256;
  - else, with u = t − StartDelay and L = Length·g: while u < L, +0x50 += sin(2π·Rate·u) ·
    ((2·+0x520 − 1)·Randomness·0.01 + 1) · (1 − u/L) · Loudness.
- 4166E0, with p = vehicle +0x185C (the drivetrain's throttle):
  - below 0.5 (negative counts as 0) the lift timer +0x540 += dt; at 0.5 or more after a lift,
    +0x544 = (rand & 0xFF)·0.0017647 + 0.05 s and +0x540 = 0;
  - +0x4C = (1 − s·o·(1 − p))·MaxLowLoadEffectMultiple + (1 − MaxLowLoadEffectMultiple), with
    o = clamp((+0x540 − +0x544)·100) and s = clamp((FadedOut − mph)/(FadedOut − FullVolume)).
- Below 10 mph, +0x54 ×= mph·0.1. Then 44BAD0.

**44BAD0 [O].** In neutral the voice's volume parameter is set to −48 dB and nothing else. Else,
with g (reverse as first):
- the shift speeds: up = +0x191C[g], down = +0x1944[g]; an up speed above 90 (the top gear's
  10 000) is replaced by +0x1918[g]·(+0x18F4[g] / +0x18F0[g]), the previous gear's up speed scaled
  by the ratios;
- t = (+0x1C − down)/(up − down); base pitch = lerp(entry basePitch, maxPitch, t), unclamped;
- volume factor v = 0.5·+0x44 + 0.5 and pitch factor q = 0.1·+0x48 + 0.9, each pulled towards 1
  by +0x4C (exactly 1 at +0x4C ≥ 1); above the up speed v −= t − 1;
- 413130 over the Gearwhine CollisionInfo (minVel 5, maxVel 50, minVol 1.0, maxVol 0.6): below
  +0x1C = 5 m/s, lerp(0, 1.0, +0x1C/5); above, lerp(1.0, 1.0, …) = 1.0. maxVol 0.6 is never
  read, so the intended fade over 5–50 m/s does not happen (an original data/code mismatch,
  ported as is);
- level = lin2db(+0x54·v·factor) + (vehicle +0x185C − 1) + car record +0xC8 (carsetup VolumeTrims
  `gear`, −1 dB in the Lacetti); pitch = +0x50·q·base pitch.

**Parameters [O].**
- carsetup `GearPresets`: four presets (holden, truck, andy, staff), Gear1…6 (truck 8), each with
  basePitch, maxPitch and the sample `0N_gear`; the car names one (`GearPreset`, record +0x20).
  The Lacetti uses holden: 0.75–1.12, 0.85–1.023, 0.95–1.023, 0.9–1.05, 0.9–1.123, 1.0–1.2.
- gear.ini (one file content shared by all 45 cars): `[GearWhine]` EnvelopeFadedOutSpeed 80,
  EnvelopeFullVolumeSpeed 40, MaxLowLoadEffectMultiple 1, MPHForNormalEnvelopeRate 40;
  `[Envelope]` Length 7 s with 128-entry Volume (0.16–1.0) and Pitch (0.96–1.14). FreqAt200mph/B,
  MaxBalance and VolumeSpeed are loaded but 4518E0 does not read them.
- engine.ini `[Physics]` GearWhine = 3 in all 45 cars, so 42F770 reads fUpshiftWhineLength 0.01
  (one car 0.4), Loudness 0.075, Randomness 75, StartDelay 0.01 (one car 0.1), Rate 10.

**Port.**
- `grid_formats::audio_car_setup`: the car's GearPreset entries (`Setup::gears`).
- `grid_tools::engine_audio_whine`: `Settings` (preset, gear.ini, engine.ini, CollisionInfo,
  trim), `Input::vehicle` (the vehicle words above), `Whine::frame` (4518E0 with 437A20, 416820,
  4169A0, 4378A0, 4166E0 and 44BAD0) giving the entry, level and pitch. `Voice::pack` carries it in
  one word, with a start counter so a repeated or dropped tick restarts the sample once per gear.
  rand is an xorshift [I: the CRT sequence is not reproduced].
- `mech_audio`: the bank also loads `01_gear`…`08_gear` as the `Gearwhine` info (6/10 m, Gearbox
  group, GearBox emitter); `Voices::whine` restarts on a new start or entry and otherwise only sets
  level and pitch. [O] Every `01_gear`…`08_gear` in the 45 banks carries the WIP loop flag, so the whine loops
  for as long as the voice lives; in the Lacetti's bank (`mec_lac`, the same samples as `mec_ply`) gears
  1–6 are 1.0–1.7 s loops at 40 kHz and gears 7–8 are 116-frame stubs.
- grid-app: the player's whine runs once per vehicle tick on the main thread (dt 0.016 s, reset
  per segment) and rides the engine mailbox with the tick's control; the decoder hands it to the
  mixer. The race tool's `GRID_ENGINE_AUDIO_TRACE` gains a `whine` column (the packed word).
- [I] The original runs 4518E0 per rendered frame, so its 0.1-per-frame smoothing depends on the
  frame rate; the port runs it per 16 ms tick like the engine controller.
- Not ported: opponents' whines (AI group, x = 0; no mechanical voices for opponents yet), the
  velocity 42C220 gives the voice, the 0 mph frequencies.

**Render [port, offline].** Solo Lacetti, Donington, the same lap as §23 (race output and the
first five trace columns are identical): the `whine` column holds a voice on every tick, 16
restarts (one per gear change, counter mod 16). Under the AI's throttle (0.8–0.96) the voice level
is −1.0 to −4 dB (mean −1.2 to −1.8 dB per gear; gear trim −1 dB), with −50 dB at the start
(0 mph). Pitch spans per gear: 1st 0.75–1.10, 2nd 0.84–1.06, 3rd 0.95–1.04, 4th 0.91–1.07,
5th 0.93–1.12. At the bumper view (GearBox 2.35 m, 0 dB distance term; Gearbox group −18 dB) the
whine adds an RMS of 0.027–0.032 against the engine's 0.12–0.15 (`local/mech/render-03/whine.wav`
minus `clunk.wav`). The other variants are bit-identical to `render-02`. The authored 4 s tail
has no whine, since it has no vehicle. Not compared with the original by ear or capture.

**A preset entry plays the sample it names (backlog row 167, 2026-12-10) [O, V test].**
- 4377F0 takes `idx = [ecx+0xC]+0x504 − 1` (the gear − 1; reverse, 8, gives entry 0). It starts
  the sample named by the field at preset `[+0x20] + 8 + idx·0xC`. The entry selects a sample by
  name; it is not a slot number in the bank.
- Ten cars' presets name `05_gear` again for entry 7: spk, dbr, 911, esp, lam, sal, tch, ccx, zon
  and ccg. F578 refused any preset whose entry k was not `{k+1:02}_gear`, so these cars played
  no whine at all (98 `whine_failed` lines in the L03 night gate, F1146).
- Port: `mech_audio::whine_sample` maps a sample name to its slot among the bank's
  `01_gear`…`08_gear`. `engine_audio_whine::Settings::samples` holds each entry's slot, and
  `Voice::sample` carries the slot, not the entry. A preset is refused only for a name the bank
  lacks. No car-specific code.
- Tests (grid-tools):
  - `a_preset_entry_plays_the_sample_it_names`: a 7-gear preset whose 7th entry names `05_gear`
    plays slot 4 in 7th gear;
  - `the_cars_with_a_shared_seventh_gear_sample_load` (purchased data): all ten cars load, and
    their entry 7 maps to slot 4.

## 25. Opponents' mechanical sounds; the voice pool (F582)

26 October 2026, Claude Code (car-series, owner task "the remaining missing sounds", item 1). Static
(`tools/re/grid_re.py`) and offline renders; GRID was not launched.

**Which mechanical sounds other cars play [O].**
- Clunk: player only. 414750 sets +0x310 only when the car's +0x6C is 0 (41487F: `cmp [edx+0x6c],
  0; jne`), and 451580 plays GearClucks only while +0x310 is set.
- Turbo: player only (44D840 runs while car-audio +0xA4D8, §22).
- Backfire: every car. 451770 runs 451260 for each car's controller; 411120 sets +0x334 on every
  car but the focused one, so other cars play Detonations at x = 0 (−30 dB, pitch 1.0), ExhaustDet
  10/40 m, on their +0x124 group (AI 0x11).
- Whine: every car (§22, §24); 416A70 gives other cars group 0x11 and voice priority +8 = 0.

**The voice pool [O].** 43EC80 sets the backend's voice count from `system/hardware_settings_config.xml`
`<audio_card><audio mixing=… voices=…>`: software mixing (the shipped setting, `voices="120"`)
uses 120, otherwise `voices` (default 50, capped by the card). The sfx_quality options set 119, 120
and 121. The VoiceManager update A32B70 binds waiting voices to free channels after sorting them
(A32DE0, a shell sort on A23530); with no channel free, A31E30 steals the first playing voice
that the waiting one outranks (A23530: higher priority +0x40, then +0x70), else the voice is
dropped ("can't find anything less important"). The priority is StartVoice's argument (435690's
fourth, the whine's +8: 0 for other cars). No variety or CollisionInfo carries a priority.
- [I] So other cars' whines are the first voices stolen once 120 play. The port has no voice
  pool for any sound (engines, tyres, collisions, mechanical); with 12 cars it plays everything.
  Ported in §45.

**Port.**
- `engine_audio_continuous::Mixer::player`: the clunk and the turbo only for the player; the
  backfire at x = 1 for the player and x = 0 for others.
- grid-app loads every field model's mec bank and whine settings; each opponent's decoder has its
  mechanical voices; every car's whine runs per vehicle tick on the main thread (`CarWhine`); each
  opponent's levels are the AI group (with the Effects trim) at its own GearBox, Exhaust and
  EngineBay emitters, measured from the camera like its engine.
- Probe `grid-mech-audio`: variants `opponent-base` and `opponent`, the traced Lacetti as an
  opponent 3 m from every emitter (AI group, Bonnet camera −8 dB).

**Render [port, offline].** `local/mech/render-04/`: the player variants are bit-identical to
`render-03`. As an opponent at 3 m, its whine and backfire add RMS 0.085–0.10 against its engine's
0.15–0.19, three times what the player's own add at the bumper (0.03): the AI group is −8 dB in
the Bonnet camera, the player's Gearbox group −18 dB, and 3 m is inside the whine's 6 m minimum
distance. The table makes a close opponent's whine louder than the player's own [I: as the
original's table gives it; not compared with the original by ear or capture].
- Not ported: opponents' turbo and clunk (the original has none). The voice pool and stealing:
  §45.

## 26. The handbrake ported; wind is never started (F583)

26 October 2026, Claude Code (car-series, owner task item 4). Static (`tools/re/grid_re.py`
decompile/dis, cache `local/re-cache`) and offline renders; GRID was not launched.

**43C320 [O].** 457BE0 calls it once a frame for the player's car only (458C92, inside the
car-audio +0xA4D8 block).
- The input is 9961B0(8), the byte at vehicle +0xE38: the port's handbrake byte
  (`source_vehicle.rs`, `controls.handbrake`).
- A latch of three bytes: +0xA5E8 pulled, +0xA5E9 released, +0xA5EA played. The constructor 43B1F0
  sets pulled 0, released 1 and played 0 (43B5FD..43B60A).
- With the input set and released set: pulled 1, released 0 (played stays). With the input clear
  and pulled set: released 1, pulled 0, played 0.
- While played is clear: pulled plays `hbrakeon` (M+0x128, read as [P+0xB8], 43C3A8), else released
  plays `hbrakeoff` (M+0x12C, [P+0xBC], 43C515); then played = 1 (43C677).
- [O] So the first frame plays `hbrakeoff` once, before any pull.
- The one-shot goes through 421B70 at 0 dB, pitch 1, Doppler 1 (the voice template; §32 corrects an earlier "0"), at the Cockpit emitter
  car-audio +0x7E0, group car-audio +8 (Other Mech, 9), priority +0xA3C4.
- Varieties (car_genmec): `hbrakeon` (handon1, handon2) and `hbrakeoff` (handoff1, handoff2), preset
  Handbrake 4/8.5 m.
- This corrects §7.4: the varieties are read through P = M+0x70, not unused.

**Wind [O].** No reader of M+0xF8/+0xFC (`WindSlow`, `WindFast`), as [P+0x88]/[P+0x8C] or
directly, in all of .text (a P-tracking scan) or in the 685 decompiled audio functions of
the audio code range (`local/sounds-research/callers.md`). Group 20 (Sense Of Speed) is used once, by the front-end ambience loop 44A9D0,
so §7.4's "no play call passes group 20" holds for races only. Wind stays unported: the original
does not play it in races.

**Port.**
- `mech_audio`: the bank also reads `car_genmec.WIP` and loads the `hbrakeon`/`hbrakeoff`
  varieties with a constant curve (0 dB, pitch 1) and their preset distances.
  - Route (Other Mech group, Cockpit emitter).
  - `Levels` gains the Other Mech group and the Cockpit distance.
- `engine_audio_continuous::Mixer`: `handbrake` input and the three-byte latch above, player only;
  `reset` sets it as 43B1F0 does.
- grid-app:
  - the player's mailbox word carries the handbrake byte in bit 60;
  - the mixer level of Other Mech is published with the other player groups;
  - the Cockpit distance comes from the car setup's cockpit offset.
- The race tool's `GRID_ENGINE_AUDIO_TRACE` gains a `handbrake` column. The probe
  `grid-mech-audio` gains a `handbrake` variant, with the handbrake pulled in the authored tail.

**Render [port, offline].** `local/mech/render-05/`, the same solo Lacetti lap. Since F579 the
lap differs from §24's from tick 1518; the race tool built from origin/main gives the same race
and trace as this one. The AI never pulls the handbrake (the trace column is 0 on all 5600 ticks),
so the `handbrake` variant (Other Mech −11.5 dB, Cockpit 1.91 m from the bumper ear) has three
events over `base`:
- the first frame's `hbrakeoff` at 0 s (RMS 0.055, peak 0.26);
- the authored pull at 90.10 s (`hbrakeon`, RMS 0.055);
- the release at 91.10 s (`hbrakeoff`, RMS 0.065).
Not compared with the original by ear or capture.

## 27. Damage and suspension sounds of the player's car ported (F586)

26 October 2026, Claude Code (car-series, owner task item 4). Static (`grid_re.py`
decompile/dis, cache `local/re-cache`) and offline renders; GRID was not launched.

457BE0 calls, for the player's car only (car-audio +0xA4D8 set), 4560E0, 43C320 (§26), 44DF60,
453A70 and 4562F0 every frame; none was ported before. With P = [[car-audio +0x2C] +0x18] = M+0x70
(§7.4) the CollisionInfos they read are P+0x10 SuspensionUp*, P+0x14 SuspensionDown*, P+0x18
DamageBreak, P+0x28 DamageSuspension, P+0x2C DamageSteering (an impact-variety table: +0x28 Start,
+0x2C End, +0x30 EndDammy) and P+0xC8 damageEngineLoop (car_genmec).

**Inputs [O].** Car-audio +0x24 is the vehicle.
- 9961D0(i) = vehicle +0xE18 + 4i, negated for i = 6 (×[CB0948] = −1): 2 = +0xE20 the brake,
  6 = −(+0xE30) the steering. 9961B0(8) = +0xE38 the handbrake (§26).
- The damage object is [car-audio +0xA338] + 0xAB20 = vehicle +0xCDF0 (41DB20: +0xA338 =
  98DA40(vehicle) = vehicle +0x22D0), the component levels of MECHANICAL_DAMAGE.md [I: offset
  arithmetic, consistent with the port's `0xcdf0 + 4i` levels]:
  99A4D0(i) = +0xCDF0 + 4i (3 = engine temperature), 99A540(i) = wheels +0xCE08 + 4i (i < 4, else
  0), 99A580(i) = suspension +0xCE18 + 4i, 99A5C0(i) = brakes +0xCE28 + 4i.
- Wheel i's record: vehicle +0x1990 + 0x150·i; its position is transformed by the car matrix
  car-audio +0xA3F0 (or 422200 in the other camera branch).
- r = vehicle +0x1894 / +0x17A4, the engine speed over its maximum.

**44DF60, engine damage loop [O].** l = 99A4D0(3), the engine temperature level.
- l ≤ 0.1: stops the voice +0xA3A4.
- Otherwise the first frame starts `damageEngineLoop` (`dam_engine`, preset enginedamage) with the
  car's +0xA3C4 priority, group car-audio +0x10 (Engine) and returns.
- Later frames: v = 1, or (1 − (r − 0.3))² for r ≥ 0.3; v = clamp(min(v, l), 0, …); v = 0 while
  [+0xA494] +0xD8 is set; pitch = clamp((r − 0.3)·0.5 + 0.5, 0.5, 2); level lin2db(v), position
  emitter +0x7B0 (444280 clamps the level to −48…0 dB and the pitch to 0.5…2).

**453A70 / 44DB50, brake damage [O].** b = 9961D0(2), the brake pedal.
- b ≤ 0.1: stops every wheel's voice +0xA340 + 4i.
- Otherwise for each wheel with brake damage d = 99A5C0(i) > 0.1: the first frame starts
  `DamageBreak` (`dam_brake`, group car-audio +8 = Other Mech) at −48 dB.
- Later frames, at the wheel's position: s = |car velocity| (A69800 on [vehicle +0xDB0]: body +0x220,
  the linear velocity); a smoothed brake +0xA350+4i follows b at
  0.2 a frame (zeroed while wheel +0xC8 = 0, no contact); x = s·0.2 below 5 m/s, else 1;
  level lin2db(smoothed·x·d·0.75); pitch = 413130 (a clamped lerp) from 1.05 down to 0.975 over
  0–5 m/s, then 0.975 up to 1.025 over 22.5–40 m/s, − 0.05 + 0.05·b.
- 44DB50 reads `mechanical_damage_gain` only in a removed block (Ghidra: unreachable).

**4560E0 / 4441F0 / 453DA0, suspension [O].** Per wheel, with w = wheel record +0x40 (the
suspension travel [I]) and the previous value at car-audio +0xA5C8+4i:
- u = (w − previous)·100 (per frame); u = 0 ends the whole loop for that frame (a `return`).
- u > SuspensionUp minVel: 4441F0 plays the SuspensionUp soft/med/hard CI (by u) once, latched in
  the per-wheel byte manager +0x4E68 + 6·slot + i until u falls back; u < −SuspensionDown minVel:
  the same with SuspensionDown and |u|; else the latch clears.
- 453DA0 with u·0.01: if suspension damage 99A580(i) ≥ 0.2, x = damage·|car-audio velocity
  +0xA480 (four components)|·|u·0.01| starts or updates the `DamageSuspension` one-shot (CI 0.01–2.5,
  −48…0 dB, pitch 0.9–1.1) at the wheel, group car-audio +0xC (Displacement).

**4562F0 / 454430 / 44ED30, steering damage [O].** m = max(99A540(2), 99A540(3)) (the rear
wheels' damage [I: wheel order]), s = 9961D0(6).
- m ≤ 0.3 or |s| ≤ 0.05: stops the voice +0xA370 (after one more 454430(0)).
- Otherwise the steering smoothed at +0xA4A8 follows s at 0.1 a frame; 454430(|smoothed|) starts or
  updates the DamageSteering loop at the Cockpit emitter +0x7E0, group car-audio +8: the CI is the
  first of Start (0–0.8), End (0.8–1.0), EndDammy whose range holds x; level and pitch interpolate
  its range. While the voice plays and x > End's minVel + k (k = 0.1, or 0 at x = 0), the counter
  +0xA4AC grows by [CAF888] = 1 a frame and x += sin(c·[CB4418] = 1/3)·sin(c·0.1)·k (BF4E44 is the
  CRT sine, §20).

**Constants [O]** (read from `local/compatibility/grid-unpacked.exe`): the brake pitch ends
[CB4AFC] 1.05, [CB503C] 0.975, [CB5044] 1.025, the bend [CB5048] 22.5 with slope [CB5040]
0.0571 (1/17.5), the speed limit [CB093C] 5.0, the brake term [CB082C] 0.05; the grind step
[CAF888] 1.0, [CAFCD4] 0.1, [CB4418] 1/3.

**Port.**
- `grid_tools::damage_audio`:
  - `Input::vehicle` reads the words above, and the body velocity for the speed.
  - `Damage::frame` runs 4560E0, 44DF60, 453A70 and 4562F0 in 457BE0's order, once per vehicle tick. It returns the loops (engine, four brakes, steering), loop stops and one-shots, each with its place (EngineBay, Cockpit or wheel i) and group.
- `collision_audio`:
  - the bank also loads the `car_genmec` samples its varieties name;
  - `Curve::contains` and `Listener::cooled` (435EA0 with its cooldown) are public;
  - the mixer's loops take slots (`LOOP_SLOTS` and up for the damage loops) and can stop.
- grid-app `collision_sound`:
  - the player's damage sounds run after its contacts each tick;
  - a wheel's place is its record anchor through the car pose, and EngineBay and Cockpit are the carsetup offsets;
  - Engine and Other Mech are heard from the camera, as the engine and mechanical voices are; Displacement is heard from the car, as the player's other collision one-shots are [I];
  - a new segment resets the state and stops the loops.
- [I] Two simplifications:
  - 453DA0's playing one-shot is updated by 44F160 in the original. The port instead blocks a new one for the variety's longest sample length.
  - [+0xA494] +0xD8, which silences the engine loop, is the stall latch of 436640 (§54). The port reads the same comparison from the vehicle; a replay takes it from a stopped engine.
- Not ported: the per-frame rates (the original runs these per rendered frame; the port per 16 ms tick); opponents (the original has none).

**Shipped thresholds [O]** (asset test `shipped_damage_sounds_load`). SuspensionUp Soft/Med/Hard:
minVel 2/6/15, maxVel 6/15/30, −7…−4/−3.5…−1/−2…0 dB. As §7.4 found, the Up CIs name the Down
varieties and the Down CIs the Up varieties. A bump therefore needs at least 2 cm of travel in one
frame. DamageSteering Start 0–0.8 (−50…−2 dB), End 0.8–1 (−30…−2), EndDammy 1–1 (−40…−2).
DamageSuspension at 0.01–2.5 starts at −48 dB, so with the −8.5 dB Displacement group (Bonnet
camera, Normal mode) x must exceed about 0.5 (for example damage 0.8 · 20 m/s · 4 cm) to clear the
−48 dB floor of A23B70.

**Render** (`grid-probes` `grid-damage-audio`, `local/damage/render-02`, `analysis.txt`; Lacetti,
bumper view, authored 16 s script, mono; `off` = every damage level 0). Seen in the trace and the
levels, not by listening:
- 0–4 s engine loop (temperature 0.6, revs 0.3→1): off silent, on −30.1 dBFS RMS.
- 4–8 s brakes (0.8 pedal from 30 m/s, brake damage 0.6): off silent, on −18.8 dBFS RMS.
- 8–12 s steering sweep ±0.6 (rear wheel damage 0.5): off silent, on −46.7 dBFS RMS (Start CI).
- 12–16 s bumps of 8 and 20 cm at 20 m/s (suspension damage 0.8): off has 9 bump one-shots, on
  has the same 9 plus 8 DamageSuspension one-shots (17), at −9 to −14 dBFS peak per bump in both.
  The per-bump peaks differ between off and on because the random sample pick diverges.
- An earlier render (`render-01`) with 1.5 cm a tick bumps and damage 0.5 played no one-shot.
  Both thresholds above explain that, and the script was changed.

## 28. The OSD timer box sounds are online-only (research, F589)

27 October 2026, Claude Code (car-series, owner task item 2: countdown and HUD beeps). Static only
(`grid_re.py` dis/xrefs/decompile; the scripts `$TEMP` and the full `.text` listing are not kept); GRID
was not launched. The start lights, drift cues and flashback (§7.6, F452) are already ported; what
remained was the OSD timer box of §7.1.

**The box [O].** The `object/messagebox=counter` widget (vtable 0xCEC0B8, constructor 0x69FF90,
names `object/timer_segment=seg1..4.anim`, `timer_stash.anim`, `go`, `messagebox_anim.anim`):
- Start 0x6A0390 (from the deferred OSD command 0x6C0070, queued by 0x6C1240): +0x140 = the
  remaining time, segment timers +0x144…+0x150, last number +0x15C = −1, done +0x154 = 0. If the
  message's second value is ≥ [0xD85A50] and below the remaining time, the update is run 100 times
  with +0x160 set (a silent fast-forward).
- Update 0x6AD220 (vtable slot 1): remaining −= dt; n = floor(remaining); when n changes the box
  prints `%d` and plays HUD `sfx` `countdown_timer` (n > 0), or `countdown_go` (n ≤ 0, then done).
  The sound needs the OSD's sound object and is skipped during the fast-forward.

**Who starts it [O].** 0x6B0790 queues the start. Its two callers, 0x6B6CE0 (OSD start; sets +0x2A8)
and 0x6BF070 (OSD update while +0x2A8), ask the provider at OSD +0x214 through its vtable +0x1C:
`bool get(float *remaining, int *total, char **text, bool *shown)`. The provider is set from
[[race +0xC0] +4] (0x6B0540, 0x6B6B20, 0x6B8FB0) or passed to the `playerspositioninterface`
constructor 0x6B5240.
- The race-session base 0x7F0500 (vtable 0xCFF378, constructor 0x7FC2B0, built by 0x67A9F9; its
  slot 9 is the Le Mans countdown 0x80E5E0 of LE_MANS.md §2.4) clears `shown` and returns false:
  no timer.
- The only override found, 0x6F9D70 (vtable 0xCEFE10, constructors 0x6E78A0 and 0x6EC3D0, beside the
  `racedriver-pc.live…demonware.net` hosts), belongs to the online session. It reports the box once
  (+0x95), with total 30 and remaining = min(server ms (0x6E4230) / 1000, 30), only in session modes
  4 or 0xB (0x46DBF0, an XOR-protected word).
- [I] The override search covered every function referenced from .rdata whose first return is
  `ret 0x10` and that stores a byte and a dword through pointer arguments. A longer override with a
  different shape could have been missed.

**Conclusion [I].** `countdown_timer` and `countdown_go` belong to an online 30 s timer, not to
single-player race starts (those use the start lights, §7.1). The port has no online play, so
there is nothing to port. Not ported, and correctly so for offline play.

Side finding: the port shows `object/messagebox=counter` with 3, 2, 1, GO at every race start
(`race_osd.rs`, from the time-trial countdown). In the original, single-player race sessions do not
start the box. Fixed in F590: races no longer show it.
`drift_countdown_1` stays unported: it comes from `Osd/dial2.pssg` animation notes on the drift
combo timer, and the port does not show that group.

**Sizes of the speech and music items [O data, I estimates]** (F589, for the owner's ordering):
- **Music (large).** Superseded by [MUSIC_RESEARCH.md](MUSIC_RESEARCH.md) (31 October): the WIM files are 8-channel G.711 μ-law stems, `raceend.WIM` is Le Mans music, and +0x121 means "race music on". The original paragraph follows. The original plays race music. 0x4127C0 (the `cmr6_audio_music_manager`
  stream chooser) picks `audio/music/raceend.WIM` at the race end. While +0x121 is set it picks
  `music0%i.WIM` with i = rand & 7 + 1. In a replay it picks `replay%i.WIM`, starting at channel
  pair (n & 3)·2. A `race_music_option` (0x4A9E80, `DataRaceMusicToggle`) switches it; its default
  was not traced. Eleven WIM streams of 27–30 MiB each (330 MiB) are in CMSamples.dic at 32 kHz with
  flags 0xF0. The data is compressed (7.7 bits/byte, no Ogg, RIFF or Vorbis framing; no PCM channel
  layout from 1 to 8 channels is smooth), and the CMStream system decodes it with a "compression
  factor". Porting needs that codec reverse-engineered first, then the stream manager (start, stop,
  fades, stems).
- **Speech (large).** `audio/speech/<en|fr|ge|it|sp>/`, 2.5 GiB in total; English has 3814 lines,
  589 MiB, in 21 folders (garage, highlights, intro, damage, position, rules, teammates 518,
  performance, accidents, named AI, strategy, end of race, touge, drift, derby, Le Mans, start race,
  AI names 541, player names). The lines are headerless PCM16 mono, which decodes trivially. The
  work is in the triggers: `eventSpeech.bin` (290 KB) and `audioEventSpeech.bin` (148 KB) map race
  events to lines, read by `audio_event_speech_manager` and `cmr6_audio_speech_manager`. That needs
  their formats and the event semantics (position, gaps, teammates, damage, accidents, strategy),
  most of which the port has only in part. A first slice (start race, position, end of race) is
  medium; the full spotter is several pushes. The rule engine and parameters: docs/SPEECH_AUDIO_RESEARCH.md (F594).

## 29. Loops held after the race end, a wreck or a pause (backlog row 95)

Since 2026-12-22 the crowd and the ambience are no longer silenced by a race freeze (§57); the car
voices still are.

30 October 2026, Claude Code (car-series; owner report F639: after critical damage and the race
end, the sound can freeze in its last state and loop until exit). Static and offline; GRID was
not launched.

**The port's path [V code, test].**
- `Paced` (`audio_pacing`) and the collision mixer hold the last value they were given. The
  engine and tyre voices stop on their own: an Update system mutes them when the race is frozen,
  paused or failed (F434, `Listening::stopped`).
- The collision source's loops have no such system. That covers each car's scrape (453710/458780)
  and the player's damage loops (engine, brake, steering, suspension; 457BE0). Their level arrives
  only from `collision_sound::tick`, once per vehicle tick.
- After terminal damage, grid-app retires the player and, in a field race, the opponents
  (AUTHORED), so `standings.over()` holds. `drive_tick` then returns at once, and so does the
  collision tick. Whatever scrape or damage loop played at the wreck loops at its last level
  until exit. The same holds at any race end that freezes the cars mid-scrape, during a pause,
  and after a drive failure.
- Test `looping_voices_fall_silent_when_the_ticks_stop` (grid-app, purchased data): a loop fed
  each tick as a scrape is.
  - Without the fix: engine and tyres are silent within 1 s of a pause or a failure, but the
    collision loop keeps its level.
  - With the fix: all three are silent, and the loop returns when the ticks run again.

**The original [O static].**
- The cars keep simulating after a finish and a wreck; there is no race-end freeze. 0x458D00
  calls 457BE0 (the per-frame car audio, 458780 inside) for every one of the 20 car audio slots
  every frame. A scrape voice with envelope g ≤ 0.1 is set to −48 dB (0xCB0BC0), and g halves
  each frame while the car is slow or has no impulse (§10). So a resting wreck's scrape fades
  out by itself.
- After 457BE0, 0x458D00 marks a car whose state (+0x20 → +0x6C) is 3 as an AI car audio
  (+0xA6B4 = 1, [+0xA494]+0x334 = 1). These are the flags 0x411120 sets for every car but the
  listened one: not a stop.
- Pause: the Paused mix mode drops every car and world group to −48 dB (§2).
- The voices end when the race is torn down, not at the finish line. EndOfRace only lowers the
  groups when the results appear (§13.2).

**Fix.** `collision_audio::Mixer::hush` makes every loop glide to silence and keeps its place.
grid-app's `collision_sound::audibility` (Update) sends it once when the ticks stop: race frozen,
paused or failed, the condition the engine and tyres use. The next tick's levels bring the loops
back, and the tick clears the flag. It logs `collision_audio version=2 event=hush`. One-shots
play out as before. [I] Silence stands in for the fade the original's continuing simulation would
give. Not heard (muted).

**The fix missed a wreck and a retire (2026-12-10) [V code, test].**
- `Listening::stopped` required the player's finish (`trial.finished() && standings.over()`).
- A wreck finalises the standings (`drive_tick`, terminal damage or the autopilot's removal
  request). Retire from Race and F do the same. In all three cases the ticks freeze, but the
  player has not finished, so `stopped` stayed false.
- The engine, tyre, collision, crowd and ambience voices therefore kept their last tick's level
  behind the wreck and results screens. This is the reported symptom.
- The F648 test only covered a pause and a drive failure, which use their own flags.
- Fix: one shared rule, `drive_tick::race_frozen`. The tick freeze and `Listening::stopped` both
  use it, so they can no longer disagree:
  - a single-car event freezes at the player's finish;
  - a field race freezes once the standings are over, whether or not the player finished.
- Tests (grid-app):
  - `a_field_race_freezes_when_the_standings_are_over`: unit test of the rule;
  - `a_wreck_freezes_the_race_and_its_sounds` (purchased and private data): sets the
    terminal-damage word (+0xD234), then checks that the player is Wrecked, the ticks stop and
    `stopped` holds;
  - the ten `retire_from_race_shows_the_results_on_*` tests now also check `stopped` behind the
    results.

**The crash replay looped (2026-12-12, F1408) [V code, test].**
- The tick freeze above is not the whole story. After a wreck, post_race plays the terminal-damage
  replay (`instant_race_replay_silent`) behind the wreck screen. The port's replay player looped
  every window, so the 4 s crash window played again and again: engine, tyres, the crash one-shots
  and `audio_mode set mode=Crashed` once per loop (the owner's run-4 log shows ten loops).
- The original does not loop it: the six terminal-damage flow nodes have no `loop` link
  [O: flow.bin], and its player stops at the window's END and pauses (0x944430 → 0x944220,
  docs/REPLAY.md "Terminal window") [D]. 0x4430C0 then takes the replayed cars to −48 dB.
- Fix: the terminal session's player pauses at END (`replay::player::Player::loops`); the shared
  replay level (engine, tyres, collision) falls to the floor with it. Stereo, 5.1 and HRTF share
  the voices' own levels before `Out::spatial`, so all layouts follow.
- Held replay frames: the replay controller holds the shown frame without stepping the player
  during a flashback freeze, a finish replay's fade-in, its fade to black at a loop or exit, and
  its first-sample preparation. The player stayed in Play at shuttle 1, so the held frame sounded
  at full level for about a second (the engine re-sent the same frame; the tyres repeated their
  last voices, at the replay start even the live ones from the race freeze). `Session::held` now
  marks such frames and the replay level takes the paused floor [I: the original's fades are not
  traced; silence follows the picture's pause].
- Opponent engines: without a tick, the controls were pushed again only when the player's packed
  control changed. A pause, freeze or failure while the player's engine was already silent
  (speed 0) left every opponent engine on its last control. The change key now includes the
  opponents' audibility (`pushed_key`).
- The silent flag (+0x2D) of StateInstantReplay mutes nothing [D static, F1416]. Its enter
  0x596A40 zeroes P+0xA20 (P = [ctx+0x90]+0x2200), which is the replay engine's rewind amount:
  the replay-state handler 0x63EBC0 works on the engine at P+0x10, and its call 0x923C70(mode 1)
  passes engine+0xA10 to `replay_engine_begin_window` 0x91CA80. StateInstantReplayRewind's enter
  0x596C90 writes the same field (10 s, or the terminal variants' longer amounts). A silent
  replay therefore starts at the current moment without a rewind step, and its enter posts
  UpdateMessage_ReplayState itself. Only the state's load 0x57B1B0 (writes) and enter 0x596A40
  (one compare) touch +0x2D among its methods (vtable around 0xCD8AC4). The crash replay's sound
  follows the ordinary replay level (0x4430C0) [I: "silent" names the missing rewind sweep]. 0x57B500, another reader of the controller's +0x9FC beside 0x4430C0, sets the controller's mode for a
  non-terminal replay state and is otherwise unnamed [D].
- Tests: `a_window_without_a_loop_link_pauses_at_its_end` (player),
  `the_terminal_damage_replay_pauses_at_its_end_and_falls_silent` (no game data: a wreck session
  plays once and ends at −48 dB, a pause-menu replay still loops at 0 dB),
  `the_pushed_key_bit_is_free_in_a_packed_control`, and `looping_voices_fall_silent_when_the_ticks_stop`
  gained a race-end stop (a time limit ends the trial mid-drive; engine, tyres and the collision
  loop must be silent 2 s later).

**A replay's first frame and the finish replay's exit (2026-12-13, F1411, row 276) [V code, test].**
- Tyres: each car's decoder holds a queue of voices (`Paced`). At the race freeze the queue keeps
  the last live voices, muted only by the audibility flag. A shown replay makes the voices audible
  at once, so those live voices sounded until the replay's first crossed tick, and at a replay's
  end the replay's last voices sounded until the next live tick. `tyre_sound::replayed` now
  replaces every car's queue with its new driver's voices at both switches (`restart_voices`).
- Finish replay: the race was classified (`Standings::finalize`) only at `Finalize`, after the
  replay. On the frame the replay exits, `driving.paused` returns to the race's value, so cars
  still racing ticked once, audibly, behind black. post_race now classifies the race when it asks
  for the finish replay; the replay holds the cars anyway, so the classification is the same.
- Tests: `a_source_switch_drops_the_queued_voices` (tyre_sound); `the_finish_replay_keeps_results_hidden_until_exit`
  now checks that the standings are over when the replay starts and that no tick ran between the
  replay's exit and the results.

**The other tick stops and main-thread stalls (2026-12-13, F1412, rows 273 and 272) [V code, test].**
- `drive_tick` also stops at the driving script's end (`--drive-ticks`, the front end's auto races)
  and while the start hold waits for the warm-up behind the loading cover. Neither counted as
  stopped, so all five race voices held their last state there. `Listening::stopped` now includes
  both (`drive_tick::script_ended`, `StartHold::holding`). The original plays the Paused mix while
  it loads the world (§33), which keeps only Global Ambience and HUD; the port's start hold is
  silent. A replay still overrides the rule for the engine and tyres.
- Every voice synthesises from the last parameters the main thread sent, so a main-thread stall
  (a long load, the career write, a minimised window that stops the updates) looped every audible
  voice for the stall's length. `voice_out` now counts app updates (a heartbeat in `Last`), and each
  3D voice (`Out::spatial`: engine, tyres, collision, crowd, ambience) fades to silence within 50 ms
  once 250 ms passed without one, and fades back within 50 ms of the next. It acts on the voice's
  frame and its reverb send before the layout, so stereo, 5.1 and HRTF all follow. The HUD, speech,
  music and the reverb return are not watched. A voice that never saw an update does not fade
  [I: the original's OpenAL sources also hold their last parameters; the guard is port behaviour].
- Tests: `a_voice_fades_while_the_main_thread_stalls_and_returns_after` (voice_out);
  `race_start_waits_for_the_warm_up_then_never_holds_again` checks `holding`;
  `looping_voices_fall_silent_when_the_ticks_stop` gained the start hold (2 s before the first tick,
  all three loops silent) and a script-end stop.

## 30. Location ambience ported (backlog row 70)

30 October 2026, Claude Code. Static reading of the shared master (cache `local/re-cache/` of the
main checkout: 0x453200, 0x44D420, 0x4477F0, 0x447FC0, 0x4611C0, 0x461430) and the disassembly of
0x448004–0x4483A5. The original was not run. This corrects §7.5 on the AutoPlay choice.

**The object [O].** Constructor 0x4611C0 (vtable 0xCB510C; update slot 0x453200) builds the in-race
ambience object with 96 emitter slots of 0x50 bytes at +0x18E4. Its AutoPlay sub-object sits at
+0x1E0. 0x461430 is that sub-object's load step: mode 2 asks the track for its
`local_audio_ambience` name, looks it up with 0x433310 (case-insensitive) and stores the AutoPlay
at +0x21C and its bank at +0x220.

**AutoPlay choice [O static].** Every caller of 0x433310 was traced. They are:
- 0x461430: the location ambience, chosen once at load;
- 0x433738/0x433748: two fixed lookups (crowd, not ported here);
- 0x4392D0: the dev menu;
- 0x45A690: the autoplaybanks loader;
- 0x45D758: the front end.

The ambience-trigger boxes never pick an AutoPlay, so the §7.5 reading that boxes "switch the
active AutoPlay when entered" is withdrawn: their SETTING is not used for the AutoPlay [I: it
belongs to the reverb zones]. Locations without an AutoPlay stay silent.

The track models' `local_audio_ambience` values [V, test `shipped_ambience_per_track`]:

| Location | AutoPlay | Tracks |
|---|---|---|
| loc_usa | yes | Long Beach, San Francisco, Detroit, Washington |
| loc_yoko | yes | Yokohama Docks |
| loc_europe | none | Nürburgring, Spa, Istanbul, Jarama, Milan, Donington |
| loc_japan | none | Haruna, Okutama, Shibuya |
| loc_lemans | none (no `loc_lemans.WIP` either) | Le Mans |
| test | none | front end, freerace, skipfe |

So only the five US and Yokohama tracks have race ambience. The AutoPlays loc_milan,
loc_mil_tun, loc_tun_usa, loc_sf, loc_water, loc_japan1/2, loc_tun_jap, loc_britcir,
loc_spacir, loc_yokoHP and loc_yokoDocks exist in autoplaybanks but no track model names them
[O data; I: unused in the shipped game].

**Per tick [O].** 0x453200 runs while the object is active. Its listener is the first car whose
+0x6C is 0, the human player (+0x3A74 = car +0x24 → +0xDB0):
- 0xA69630 copies the body matrix into +0x3A30 (right), +0x3A40 (up), +0x3A50 (forward) and
  +0x3A60 (position). These are the port's `Runtime::pose()` rows (physical +0x1D0).
- +0x3A70 = |velocity| (0xA69800; the port's `velocity()`, physical +0x220), in m/s.
- Then 0x44D420 runs: a spawn (0x4477F0), then the emitter update (0x447FC0).

**Spawn, 0x4477F0 [O unless marked].**
1. k = clamp(10·speed, 10, 100). Nothing spawns unless random(0, 50) ≤ density·k. For loc_usa
   (density 0.12) that is 2.4 % of ticks when parked and 24 % at 10 m/s or more.
2. A uniform sample of the AutoPlay is picked, kept if random(0, 1) ≤ its preset's probability.
   Its condition and timeOfDay must match; no shipped Sample sets them.
3. A free slot is taken (0x40FD60). For a looping sample (the bank sample's format bit 20, the
   port's WIP flag 0x10), the spawn returns if the looper count is already above maxLoopers;
   otherwise the count rises.
4. r = random(minSpawiningDistance, maxSpawiningDistance). The position is the car's plus r
   times a vector whose components are each uniform between a and a + 4·forward, where
   a = −right or +right with odds 1/2 each (range(0, 4) < 2). The vector lies beside the car,
   up to four forward units ahead [I: the per-component ordering of 0x4682A0].
5. Start the sample (0x43E4B0) at its preset's min/max distance, looping per its flag, with the
   level of the update below without the fade.

**Update, 0x447FC0, per occupied slot [O].**
1. Count the tick and measure the distance d from the emitter to the car.
2. d > 117 m (0xCB4A84): stop the voice, lower the looper count for a loop, free the slot.
3. Otherwise, a one-shot whose voice has ended and with d > 10 m (0xCAFA58) plays again with
   odds 1 in 600 (random % 0x258). On the other 599 ticks its level is not touched.
4. The level:
   - band = linstep(minSpeed, maxSpeed, speed) when minSpeed < maxSpeed, else 1;
   - fade = min(1, ticks/30);
   - t = clamp(fade·band, 0, 1);
   - dB = lerp(minVol, maxVol, t) + master + lin2db(fade);
   - master = lerp(minVol, maxVol, linstep(minVel, maxVel, speed)) of the AutoPlay's
     `masterCollisionInfo` (`autoplay` for the locations), applied only above its minVel
     [I: the offsets +0x54..+0x60 are minVel, maxVel, minVol, maxVol in Curve order].
   - The location presets are minVol −1 and maxVol −48 over 0–50 m/s, so a parked car hears the
     loops at about −1 dB, and they fade out as the car speeds up.
5. The voice is then mixed on the Ambience group (12) from the Camera listener (§7.2), with the
   A23B70 distance law and the preset's min/max distance.

**Port.**
- `grid_tools::ambience_audio`:
  - `location` reads the route's `track_model.local_audio_ambience`;
  - `AutoPlay::load/parse` reads autoplaybanks.bin (presets merged into samples), the WIP bank
    and the master curve;
  - `Field::tick` is 0x44D420 with the spawn and update above;
  - `Mixer` plays one voice per slot, looped or once, with the collision loops' gain glide.
- grid-app `ambience_sound`:
  - installed when the location has an AutoPlay; logs `ambience_audio version=1 event=queued`
    or `event=none`;
  - its FixedUpdate tick runs after `drive_tick` around the player's car and sends levels with
    the group mix, the distance law and the camera pan;
  - when the ticks stop (pause, failure, the frozen race end) it hushes, as §29.

**[I] and gaps.**
- The game's random generator is not reproduced; a seeded LCG stands in.
- The free slot is taken as the first free one.
- A finished one-shot is detected by its length in the field, not by the voice handle.
- The tick is the port's 62.5 Hz vehicle tick for the original's frame (§8).
- The crowds (0x44E220 with NormalCrowd/GrandStandCrowd, Crowd group 11) are not ported yet.

## 31. Crowds ported (backlog row 70)

31 October 2026, Claude Code. Static reading of the disassembly. The original was not run. The
work-up was 0x44E220, 0x4499A0, 0x449FA0, 0x41F280/0x411460, 0x41F2D0, 0x411600, 0x41BCD0,
0x427730/0x4336E3 and the visual crowd's cell loader 0x769D50/0x963D90/0x97A630.

**The object [O].**
- The crowd object (audio manager +0x24DD0, constructor 0x427730) has 35 emitter slots (+0x40,
  stride 0x60). Every slot plays on group 11 (Crowd, E+0x18, 0x4277AD), on the Camera listener.
- At load (0x4336E3) it looks up the AutoPlays NormalCrowd (+0x1C) and GrandStandCrowd (+0x20),
  bank `env_crowd`, and the CollisionInfos `group_gasp`, `grand_gasp`, `gaspControl` and
  `gaspDistControl`.

**Cells [O, I where marked].**
- The audio's "instances" are the visual crowd's grid cells (manager +0x268, stride 0x70), built
  from `crowd_standing.bin` by 0x769D50 and 0x963D90. Only cells without moving instances are
  entered in the grid map. +0x30/+0x40 hold the box and +0x50 its centre.
- +0x14 counts the instances actually placed (0x97A630). [I] All standing instances are placed.
- +0x60 is the share of placed instances whose anim-selector type is 7. [I] That is
  `Grandstand`, the seated sets `m_gr`/`f_gr` (maps `maleSit`/`femaleSit`), so
  people·(+0x60) > 20 means "more than 20 seated spectators".
- The query 0x756E70 scans the grid, x outer and z inner, for cells whose box lies within 150 m of
  the query point. It keeps at most 250, each with the squared distance to its box, then
  0x771D30 sorts the list nearest first. That is a Shell sort with the gaps 8191, 4095, …, 3, 1
  (table 0xD08870–0xD088A0, strict less-than, not stable).
- The order matters. The spawn leaves at the first slot whose cell lies beyond its sample's
  MaxDistance, and slot i takes entry i mod count. Before the sort was ported, the unsorted scan
  order put a far cell first on Washington's grid, and no voice ever started there [V, test].

**Per tick, 0x44E220 [O].**
1. 0x411600 settles the excitement (below).
2. mph of the car (drift_mph).
3. The query point:
   - normally: car position + forward·70·linstep(1, 120, mph);
   - in the mix modes Intro (5) and EndOfRace (6): the camera position, with the forward kept.
4. The query, then the people summed over all results.
5. The count is capped at 35. The bank is GrandStandCrowd when the total exceeds 2500 people,
   else NormalCrowd.
6. If density·clamp(mph, 80, 100) > random(0, 100), spawn (0x4499A0).
7. 0x41F280 stops each looping voice the car is farther from than 0.75·its MaxDistance.
8. If a recoil is pending, the gasp step (0x449FA0) runs.

**Spawn, 0x4499A0 [O].**

Setup:
- s = clamp(mph/100, 0, 1).
- The slots reserved for excited samples (+0x15A4) drop to count/2 when the count is below
  them.
- Intro/EndOfRace set the target excitement to 1.3, s = 0.4 and reserve 30 slots.
- A branch on the race interface's +0x24 == 1 is the network receiver's [I]; it is not taken
  offline.

Then, for each free slot i of 35 (cell = result i mod count):
- skip cells with ≤ 5 people;
- the "grand" bank applies per cell (the seated test);
- above s = 0.5 (and outside EndOfRace), skip cells behind the car;
- pick a uniform sample. If the cell lies beyond the sample's MaxDistance, **leave the whole
  spawn** (0x449CA2);
- excitement band:
  - while the current excitement x is outside [0, 1], the reserved slots take only samples whose
    min/maxSpeed contains x (the excited and booing samples);
  - otherwise the reserved slots stay empty, and the others take only samples whose band
    contains s;
- the people count must lie in the sample's min/maxSpawiningDistance (a head-count window);
- the probability roll; the loop limit maxLoopers;
- t = linstep(minSpawn, maxSpawn, people):
  - level = lerp(minVol, maxVol, t), plus the master curve (`crowd`) over mph when not excited;
  - pitch = lerp(0.95, 1.05, t), not random;
- a one-shot below −32 dB is not started;
- the voice plays at the cell centre with the sample's min/max distance. Its level and pitch
  never change after the start. Its Doppler property is 0.5 for loops once the start lights have
  begun (+0x15A0), else 0 (Doppler not modelled, §7.2).

**Excitement [O].**
- 0x424B60 (BroadcastMessage_EventMessage) calls 0x41F2D0(level = message `userData`,
  hold = `queueValue`). The messages are those of the speech data's ReactiveCrowd event, the only
  `isEventTrigger` event. 0x45EC00 puts each one whose conditions hold into the external queue
  (+0x110, up to maxMsgInQueue). 0x44BE90 sends the queue's front unless it was the last sent,
  then empties the queue.
- 0x41F2D0 reserves 25 slots for a level above 1, else 10. It takes the level and hold only once
  the previous hold has run out.
- 0x411600 copies the target into the current value. Once a non-zero hold has run out it zeroes
  only the current value, so the current value then alternates between the target and 0 on each
  tick until the next event [O; ported as is].
- The 26 ReactiveCrowd messages [V, test]:
  - starting grid 1.3;
  - overtaking and slipstream 1.2–1.3 (1 s);
  - drifts 1.2–1.4 (2 s); lost combo −1.1;
  - sat on track and wrong way −1;
  - finish line 1.2, last 1.3, team 1.4, finish without damage 1.3;
  - normal 0, normalGood 1.3.

**Gasps (CrowdRecoil) [O, ported in §34].** The visual crowd broadcasts a recoil (0x764A40). After
it, 0x449FA0 plays `group_gasp`/`grand_gasp` on query cell j, one per tick. The level is the sum
of three curves: gaspControl over intensity, the variety's own curve over people, and
gaspDistControl over the distance from the recoil.

**Port.**
- `grid_tools::crowd_audio`: `Cells` (grid, seated count, query), `Bank` (both AutoPlays over
  one decoded `env_crowd`), `Crowd` (excitement, tick, spawn, loop stop).
- `ambience_audio::AutoPlay::parse_shared` shares the decoded samples between AutoPlays.
- `speech::Manager` now evaluates ReactiveCrowd into the external queue (`SLICE` += ReactiveCrowd)
  and reports `Output::crowd`, logged `speech_audio version=1 event=crowd`.
- ReactiveCrowd reads three collector parameters the speech slices had not needed [O]:
  - `teammateLap` (0x45F590 getter, collector +0x42C): the teammate record's lap;
  - `currentDriftType` (0x4193E0, +0x158) and `lostCombo` (0x419400, +0x184): the player
    record's +0x4C and +0x78. 0x438C10 fills them from the car's drift scorer (0x64DD50 →
    entry +0x60) only when it finds one (0x4390F7–0x439107):
    - `currentDriftType` = the scorer's ratings reached (+0x20) − 1, so −1 between drifts,
      0 for `osd_drift`, 1 great … 6 legend;
    - `lostCombo` = the scorer's combo-failed byte (+0x4C), set by 0x630490 and cleared by the
      next score step.
  - Without a scorer the record keeps its values; a record clear sets 0.
  - The port copies `drift::Scorer::{rating, combo_failed}` of the player's drift entry
    (`RaceView::drift`).
- grid-app `crowd_sound`: installed on every route with `crowd_standing.bin`. It drains the
  speech's crowd events and sets each voice's gain each tick from the camera (group Crowd, the
  distance law, the pan). It hushes when the ticks stop. Logs `crowd_audio version=1 event=queued`.

**[I] and gaps.**
- The game's RNG is not reproduced.
- A finished one-shot is detected by its length.
- The excitement needs the speech manager, which runs only in races with opponents.
- The gasps were ported later (§34).

## 32. Doppler ported (backlog row 71)

31 October 2026, Claude Code. Static reading of the disassembly. A subagent surveyed every
Doppler and velocity writer; the original was not run. This completes §7.2.

**The law [O].**
- The backend sets OpenAL's Doppler factor to 0. CMStream_Update (a2cc1d–a2cd14) computes the
  shift itself for 3D voices:
  - v = position·velocity / (|position| + 0.01), in listener space, positive when receding;
  - f = 343 / (343 + v), or 0 at or below −343;
  - AL_PITCH = clamp(pitch·f, 0.5, 2).
- pitch is the voice's rate ratio: 0xA25D90 sets freq = round(native·Pitch + 0.5).
- The velocity is (the voice's velocity − the listener's) × the voice's Doppler property
  (0xA233D0). A Doppler of 0 sends a zero vector, so f = 1.
- The Not3D groups (+0x1C: 13, 14, 16, 18, 19, 20) have no Doppler: 0xA23F10 and 0xA26010.

**Voice properties [O].**
- The voice template 0xA31EA0 (0xE9C3C0) gives Doppler 1 and velocity (0, 0, 0, 987654). Every
  start copies it (0xA32120, 0xA32360, 0xA329B0).
- The writers of Doppler (+0x58) are 0x42C2C0 and the engine block of 0x42DE60:

| Voices | Doppler | Velocity |
|---|---|---|
| Engine voices, 13 handles (0x42DE60) | 0 for the human player's car unless the audio camera is Detached (3, 4); 1 for AI cars (0x42EEDB–0x42EF2D) | the car's rigid-body velocity (0xA69800, 0x42EF1B), each update |
| Whine, spindle, hiss (0x44BAD0, 0x44D560, 0x44D6D0) | 1 | the car's velocity (+0xA480) |
| Ambience AutoPlay (0x447FA1) | 0 | zero (0x435747) |
| Crowd (0x449F72) | 0.5 for a loop once C+0x15A0 is set, else 0 | zero |
| Mechanical and damage loops, 0x435690 starts | 1 | zero (only the listener moves) |
| Tyres (0x456640 chain), 0x421B70 one-shots (collisions, handbrake, …), streams | 1 | none: the fallback below |

- **Correction to §26:** the handbrake one-shot (0x421B70 → 0xA32360) keeps the template
  Doppler 1 (0xA324AF), not 0.
- **The fallback [O].** For a voice without a velocity (w = 987654), 0xA23DC0 uses its
  listener-space position change since the last update, not divided by dt (0 on the first
  update). At a 60 Hz update this amounts to v below about 1 "m/s": f stays within 0.3 % of 1,
  even for the listener's own rotation.
- **C+0x15A0 [O for the path, I for the meaning].** It is set by 0x420280, which also sets
  other manager flags. 0x420280 runs from 0x58BAF0, which hands the race intro over to the
  in-game cameras ("raceintro_cam_move_*", then "C.in_game_cameras"). It is also set by the
  message handler 0x424B90 (likely the intro skip).

**Listeners [O].**
- All four listeners start with velocity 0 (0x433AA0).
- Camera listener (0x43F570): the camera's displacement over the frame / dt. A displacement of
  8 m or more is not used [I: counted as 0].
- Car listener (0x43F7A0): the car's velocity in Internal, Bonnet and EndOfRace. In Chase and
  Detached it is the camera's displacement / dt.
- 3D_Speech: always 0.

**Port.**
- `audio_mix::{doppler, doppler_pitch, SPEED_OF_SOUND, LISTENER_JUMP}`.
- grid-app `engine_sound::ListenerMotion`: the camera's displacement / frame time, below 8 m,
  read through `Listening::camera_velocity`.
- Opponent engines (AI group, camera listener):
  - each car's `Rate` is set every frame from its position and its velocity minus the camera's;
  - `stereo::Stereo::with_doppler` resamples the car's mono mix (engine and mechanical voices)
    by clamp(f, 0.5, 2) [I: OpenAL clamps each voice's pitch·f; the mix is scaled as one, and
    the mechanical voices take the car's velocity, as the whine does].
- Crowd: `Emitter::doppler` (0.5 for loops outside Intro). The camera's velocity × that is
  applied per slot through `ambience_audio::Mixer::doppler`. The port has no race intro, so
  the flag is set from the first tick.
- Unchanged, as in the original:
  - the player's engine (Doppler 0: the port has no Detached cameras);
  - the ambience (Doppler 0).
- Not ported:
  - the fallback for the tyres and the one-shots (below 0.3 %);
  - the Car listener's velocity, which only these and the detached engine use.

**Tests.**
- `audio_mix::tests::doppler_follows_cmstream_update`;
- `stereo::tests::doppler_resamples_the_mono_stream`;
- `engine_sound::tests::an_approaching_opponent_engine_rises_by_the_doppler_factor`;
- the crowd's Doppler property in `crowd_audio::tests::shipped_crowd_cells_and_spawns`.

## 33. Paused, Intro and the state flow's other modes (backlog row 71)

31 October 2026, Claude Code. Static: the decoded `flow.bin` and `states.bin`
(`local/pause-menu/flow.xml`; `StateAudioSetState`, e.g. `set_audio_paused` mode="Paused") and
the mode rows of `GroupModeVolumes.bin`. GRID was not launched.

**Where the flow sets each mode [O].** The line numbers are in `flow.xml`.
- **Pause.** `c_pause_set_audio_paused` (6702) encloses the pause menu. The instant replay lies
  outside it, under `c_pause_event_monitor` (corrected 24 December 2026: this section said it lay
  inside, and the port's pause-menu replay was silent until then). The state sets its mode on
  entry (0x579210) and restores nothing on exit, so the replay itself sets the mode (next item).
- **A replay's own mode [O static].** The audio manager's ReplayStateChange handler 0x431470 →
  0x429640 takes the replay player's state: 1 (playing, also fast or backwards) sets
  Normal, 2, 3 and 5 (paused, the reverse mode, slow motion) set PausedReplay, 0 (ended) and 0xB (a
  scrub, which starts from a pause) set nothing. It does nothing in EndOfRace, and Normal is
  not set while +0x34D68 holds (0x412420: the game was paused from outside during a replay).
  When the replay ends, the flow enters `c_pause_set_audio_paused` again. 0x44C670 subscribes each
  handler just before it writes that message's name, as its RaceResults handler 0x41BC60 shows.
- **Leaving the pause.** Leaving the pause goes through `c_pause_set_audio_normal` (6676) to Normal,
  even when the pause came during the start lights. Reset Vehicle also ends in Normal. Restart
  goes through `restart_race` and `c_pause_set_audio_startline` (6682) into the pre-race.
- **Post-race stats.** `c_post_set_audio_intro` (7583) encloses them, so they are Intro.
- **Results.** EndOfRace (§13.2).
- **Leaving the results.** Replay, Restart, Continue and Exit run their darken
  (`overlay_fade_on_hh`) inside a Transition state (7834; per discipline 7790–8006).
- **The results replay.** It plays inside `c_post_set_audio_normal` (7561), so Normal. Its end
  hides the screen inside Transition (7576).
- **Touge finish and loading the world.** Paused (7946, 8107–8354).
- **PausedReplay.** Only the knockout tree (8469, 8560) inside `c_set_audio_transition` (8453),
  in `state_post_race`.
- **The in-race terminal-damage replay** (`instant_race_replay_silent`) sets no mode.

**The rows [O].**
- Paused: attack 0.5 s. Every group goes to −48 except Global Ambience and HUD (0), so the pause
  menu's sounds stay.
- Intro: attack 0.5 s. Engine and Exhaust −2; the other car and world groups −6; AI −6.5;
  Crowd and Race Music 0; HUD +5.
- PausedReplay and Transition: attack 1.0 s.

**Port.** `engine_sound::mix_mode` follows the flow:
- the pause menu: Paused; a replay started from it: Normal;
- leaving the pause: Normal, until the start lights end or a restart starts a new segment;
- a replay from the results: Normal;
- post-race stats: Intro;
- results: EndOfRace;
- a race's grid intro (reveal, approach, hand-off): Intro; a scripted intro: Normal;
- the countdown: StartLine;
- the darkening that leaves a results board (replay, restart, continue, exit), and the one at the end of the
  replay after the race: Transition; Continue after a touge's first run: Paused ([F2101](../log/F2101.md));
- otherwise Normal.

The engine bus and the HUD read the mode every frame, so they take Paused's 0.5 s fade. The
tick-driven sources (tyres, collisions, ambience, crowd) are frozen while paused, so they keep
§29's hush [I: the hush is faster than the 0.5 s attack].

**Not driven [I].**
- PausedReplay in the results: the port has no knockout tree. A replay does drive it (REPLAY.md §2.7).

**Before the race (row 215) [O, flow.bin].** In all four flows (`c_`, `f_`, `t_`, `m_`),
`race_intro` (the grid intro of a race or Le Mans) runs inside `*_pre_set_audio_intro`
(Intro), and `race_intro_drift`, `race_intro_dd` and `race_intro_driver_offer` run inside
`*_pre_set_audio_norma_intro` (Normal). `prerace` before it and the `state_frame_delay` after
it set no mode; `pan_to_vehicle` runs inside `*_pre_set_audio_startline`. The fourth
`set_audio_intro` (`*_pre_wait_set_audio_intro`, inside StartLine) holds only the network
participants' wait. Port: `race_start::intro_audio_mode` gives Intro, or Normal for a scripted
intro, while the reveal, its approach and the hand-off frames run on a segment that reveals;
`mix_mode` sets it before StartLine. [I] The port's countdown already runs during `prerace`,
so that wait is StartLine; the original keeps the mode the load left.

**Test.** `engine_sound::tests::mix_mode_follows_the_state_flow`,
`race_start::tests::the_race_intro_is_heard_in_the_intro_mix`.

## 34. Crowd gasps ported (backlog row 70)

9 November 2026, Claude Code. Static reading of the disassembly (0x756E40, 0x756C40, 0x608940,
0x76A620, 0x7648F0, 0x764A40, 0x41BCD0, 0x449FA0). The original was not run. This completes
§31, which left the gasps out because nothing raised a recoil.

**Recording, 0x756E40 → 0x756C40 [O].** The visual crowd's contact listener runs on every
contact of every car.
- A contact within 1 m of the averaged point of one of the car's records from this frame adds
  to that record: points summed with a count (+0x10, +4) and solved impacts summed (+0x20).
- Otherwise the contact opens a new record, while fewer than ten records are open (stride 0x30,
  count at +0x1E0).
- Each record's flag (+0x24) says the other body is static geometry (shape +0x216: the track,
  its boundary or route props, not another car) and the contact is not floor-like
  (|normal.y| < 0.2).

**Broadcast, 0x608940 → 0x76A620, 0x7648F0 [O].**
- Each frame, the previous frame's records become the read list (manager +0x3B00 written,
  +0x3B04 read).
- A record whose summed impact exceeds 2000 (0xCBD664) is broadcast as `CrowdRecoil` when the
  cooldown (+0x3B08) has run out. Its fields are +4 the averaged position, +0x10 the impact and
  +0x15 the flag (0x764A40). Each broadcast sets the cooldown to 1 s, and 0x7648F0 runs it down
  by dt.
- The original broadcasts only outside replays (0x608940, mode +0xA30). The port has no replay
  playback.

**The gasp, 0x41BCD0 and 0x449FA0 [O].**
- A recoil with its flag set starts a gasp unless one is already running (C+0x15C8). The gasp
  keeps the intensity (+0x15CC), the position (+0x15D0) and the next query entry (+0x15C4).
- 0x449FA0 runs last in each crowd tick while a gasp is active. It starts at most one gasp per
  tick: on the cell of query entry j, in slot j.
- Within a tick it skips cells with five people or fewer and moves on.
- It stops for the tick at any of these:
  - a looping slot;
  - the end of the list;
  - a cell beyond the variety's MaxDistance;
  - a gasp quieter than −36 dB (0xCB469C).
- The gasp ends once all 35 entries have been passed. EndOfRace holds it.
- A cell with more than 20 seated people uses `grand_gasp`; any other cell uses `group_gasp`.
- Level = gaspControl(intensity) + the variety's curve(people) + gaspDistControl(distance from
  the recoil to the cell centre).
- Pitch = lerp(0.95, 1.05, t), where t is that distance's position in gaspDistControl's range.
- A one-shot already in the slot is replaced.

**Shipped data.** SHIPPED_PLACEHOLDER

**Port.**
- `grid_tools::crowd_audio::Gasps` parses the four CollisionInfos and two varieties from bank
  `env_crowd`. The decoded samples are shared with the AutoPlays.
- `Recoils` covers recording and broadcast (0x756C40, 0x76A620). `Recoil` is the message.
- `Crowd::recoil` is 0x41BCD0. `Crowd::gasp_step` is 0x449FA0.
- `collision_audio::read_varieties` is shared with the collision bank.
- grid-app `crowd_sound` feeds every car's contact impacts (`contact_impacts`, the other body
  static unless it is a car) to `Recoils` each tick, and passes the broadcasts to the crowd.

**Tests.**
- `crowd_audio::tests` covers merging, the flag, the threshold and cooldown, the ten-record
  limit, the per-tick walk, skipped and far cells, the loop and quiet stops, the −36 dB edge and
  EndOfRace.
- The ignored `shipped_crowd_cells_and_spawns` test runs a hard wall hit beside the busiest cell
  of a shipped route and asserts that gasp samples start within 36 ticks, at levels in
  [−36, 0] dB.
- The ignored grid-app `crowd_sound` window test drives a wall hit through `Recoils` and checks
  that the gasp runs and that the crowd source sounds.

**[I] and gaps.**
- The game's RNG is not reproduced: the sample choice uses the port's crowd RNG.
- The impact is the port solver's solved contact +0x3C, the same field the collision sounds
  use (F479). How often real wall hits pass 2000 was not measured in a race.

## 35. Engine Treble and the "artificial" engine (backlog row 72)

9 November 2026, Claude Code. Static reading of the disassembly (0x41DE10, 0x42DE60, 0xA233D0,
0xA25D90, 0xA2C080, 0xA27780, the table at 0xEBEE28). The original was not run.
ENGINE_AUDIO_CONTROL "Treble reaches an EFX filter path" traced the chain; this section reads
the producer and the filter call.

**Producer, 41DE10 [O].** It writes car +0xA6A4, the Treble in dB. 42DE60 publishes it to all
twelve engine voices (+0x5C).
- Treble = 0 when any of these holds:
  - global +0x972C is set, +0x972D is clear, and the car is the player's;
  - the audio camera is Detached (3);
  - the car is the player's and the camera is not DetachedMultiCar (4).
- Otherwise Treble = lin2db((1 − clamp(0.02·d, 0, 1))^8) − 3, with d the distance from the
  listener to the car (+0xA420). lin2db is floored at −48, so Treble runs from −3 dB at the car
  to −51 dB at 25 m and beyond.
- In camera 4, and for the player's car there, d is measured from car +0xA460 instead. That
  point is not established.
- A flag at +0xA6B4 fades the Treble by −1 dB per call down to −96. Its setter is not
  established.

So the player's own engine has Treble 0, with no filter, in every driving view (Bonnet,
Internal, Chase). Only AI cars are filtered, by their distance.

**Backend [O].**
- A25D90 limits Treble to at most 0 dB and sets the voice's dirty flag.
- A27780 computes GAINHF = 10^(Treble·0.5·0.05). The CRT pow is 0xBF4B50; 0.5 is the Treble
  scale (0xE50908), 0.05 is 0xCAFE60 and the base 10 is 0xCB8538. With the sqrt switch on, it
  takes 10^(Treble·0.05) and then the square root. Both paths give 10^(Treble/40).
- It sets AL_LOWPASS_GAINHF on the voice's filter, and then `alSourcei(AL_DIRECT_FILTER)`.
- A per-voice offset from the table at 0xEBEE28 (initialised to −999) is added only when the
  voice has a filter bit. The engine voices' bits are not established.
- GAINHF at −3 dB is 0.841; the minimum, at −51 dB, is 0.053.

**Mixer and resampler.** The original mixes in Creative's wrap_oal 2.2.0.5 ("Generic Software"
or "Generic Hardware"). Its resampler and mix period are inside that third-party DLL and are not
read here. So the port's linear resampler and 16 ms control cadence still cannot be shown to
differ from the original's. The game side rounds rate × pitch to an integer frequency capped at
96 kHz (A25D90), and the port already does the same.

**Conclusion for row 72.** The static comparison shows no filter on the player's engine, so a
low-pass is not why the player's engine sounds "artificial". The one difference shown is that
the original dulls the AI engines with distance, and the port played them full-band. That part
is ported.

**Port.**
- `audio_mix::ai_engine_treble_db(camera, distance)` implements 41DE10's AI branch. Detached and
  DetachedMultiCar give 0 [I for camera 4: the reference point is unknown].
- `audio_mix::treble_gain_hf` implements A25D90 and A27780.
- `audio_mix::Lowpass` is the EFX low-pass at a given GAINHF: the one-pole low-pass whose gain
  at 5 kHz is GAINHF, as measured on the original's Generic Software device (§44; until
  2026-12-02 a 5 kHz cookbook shelf, which missed by up to 17 dB). At GAINHF 1 the samples pass
  through unchanged.
- `engine_audio_continuous::Mixer::treble` filters the twelve engine voices. The mechanical
  voices (whine, backfire) pass unfiltered [I].
- grid-app `engine_sound` sets each opponent's GAINHF each frame from the camera and the car's
  distance to the ear. The player's mixer keeps GAINHF 1, so its output is unchanged.

**Tests.**
- `audio_mix::tests::ai_engine_treble_follows_41de10_and_a27780`: the 0, 10, 25 and 80 m values
  and the cameras.
- `audio_mix::tests::lowpass_matches_the_measured_generic_software_filter`: the original's
  measured dB at 1, 5, 10 and 15 kHz for GAINHF 0.841, 0.345, 0.1 and 0.053 within 0.5 dB, the
  bass untouched, and an exact pass-through at GAINHF 1.

**Not done [I].**
- The +0xA6B4 fade.
- The camera-4 reference point.
- The voice filter-preset offsets.
- The wrap_oal resampler and mix period.

## 36. Menu sounds ported (backlog row 70, F772)

Static analysis of the master project (no live run). The widgets of the front-end screens call
the HUD manager's Play 0x43E770 (§7.1) through the wrapper 0x440E10. In a race the wrapper looks
up the `low_` name; on the front end it looks up the plain name.

**Play's third argument [O].** `Play(effect, a2, a3)` with a3 = 0 walks the 20 slots in order:
- a slot that still holds this effect, playing or not, drops the play;
- a free slot holding another effect forgets it.

So a non-continuous effect plays again only after a later play has taken its slot. The effect
pointer at slot +4 (+0x76C) stays set after the voice ends. With a3 = 1 the walk is skipped and the
same effect may overlap itself.

**Callers [O].**

| Effect | a3 | Caller |
| --- | --- | --- |
| `UDLR_move` | 1 | list widget 0x490F40, on a selection move (0x4910DF) |
| `select` | 0 | list widget 0x490F40, on activate (0x491151) |
| `item_discrete` | 1 | itemflow FUN_0049DA70 through 0x474100, on a value step |
| `dead_end` | 0 | itemflow through 0x474130, when the value cannot move (end of a non-wrapping list) |
| `item_continous` | 1 | slider 0x4A0CC0 on a step; the name is absent from FEMappings, so slider steps are silent; `dead_end` at the ends |
| `screen_whoosh_in` | 1 | base screen enter virtual 0x4799E0 |
| `screen_whoosh_out` | 1 | base screen leave virtual 0x479A10 |
| `back` | 0 | base screen back virtual 0x479930 |
| `overlay_on` / `overlay_off` | 1 | popup overlay show 0x49CFA0, hide 0x4936A0 and 0x4942F0 |
| `randomize` | 0 | livery designer Randomise, main menu 0x5043F0 and colour menu 0x504230 (front-end set only; no `low_randomize`) |
| `dead_end` | 0 | also the livery designer's carousels (CarouselBase update 0x500E40) at either end |

**FEMappings levels [O].**
- Front end: `UDLR_move` −13.4 dB, `dead_end` −2.4, `item_discrete` −6.4, `select` −6.4,
  `back` −1.0, `screen_whoosh_in`/`_out` −14.4, `overlay_on`/`_off` −13.4.
- In a race, every `low_` variant plays at −4.4 dB (the `ah_*` varieties; the whooshes use
  `raceintro_cam`).
- `low_back` (and `low_chat_cancel`) play `ah_back` at −4.4 dB.
- The HUD group on a front-end screen is mode Normal with the FrontEnd camera, trimmed by Effects
  Volume.

**Port.**
- grid-tools:
  - `hud_audio::Bank::load_front_end` loads the plain set, and `Bank::load` loads the `low_` set.
    Each decodes only the samples of its effects.
  - `Bank::effect` maps a cue to the set's name.
  - `Player::play` follows the a3 = 0 walk for `select`, `back` and `dead_end`.
- grid-app:
  - `hud_sound::HudSink` is the one HUD voice queue of an app.
  - `hud_sound::menu_cue` chooses one widget sound per input frame: activate or back when the
    screen changes or the menu opens or closes, a move when the cursor moves, a value step when
    a value changes, or a dead end when left/right changes nothing on a value row.
  - The event menu (front-end screen app, F767) plays the plain set:
    - `hud_sound::install_front_end`, with the level from `front_end_db`;
    - whoosh in on the first frame and out when `transition::Fade::leaving()` starts;
    - `transition.rs` is not changed.
  - The pause menu and the pre-race screens run in the race app and play the `low_` set. Pause
    open and close also play the whooshes [I: the pause screen's enter and leave].

**Deviations [I].**
- The pre-race screens (Race options, Driver aids, Video) are front-end screens in the original,
  so they play the plain set there. The port plays them from the race app's `low_` set.
- The settings sliders (volumes, tuning) play `item_discrete` in place of the silent
  `item_continous`. Their ends play `dead_end`, as in the original.
- The event menu's mouse clicks play the same cues as keys.
- Popups are ported in the pause menu and the post-race screens (F788). The career screen's
  confirmation and the event menu have none yet.

**Not ported, by the original's own behaviour.**
- Wind is never started (§26, F583).
- The OSD timer box beeps `countdown_timer`/`countdown_go` are online-only (§28, F589).
- The start lights, drift and flashback cues were already ported (§7.1, F452).

**Tests.**
- grid-tools:
  - `a_non_continuous_effect_replays_only_after_another_took_its_slot`;
  - `a_race_set_plays_the_low_variants`;
  - ignored `shipped_front_end_menu_effects_load`: both sets from the shipped banks, the levels,
    `low_back`, and a whoosh with a non-zero peak.
- grid-app:
  - `hud_sound::tests`;
  - `steps_queue_the_menu_widget_sounds` in `event_menu`, `pause_menu` and `front_end`.

### 36.1 Popups and the race pause sound (F788)

**Popups [O].** `overlay_on`/`_off` belong to the popup base class `ScreenOverlay` and every
subclass that keeps its enter and leave: `ScreenYesNo`, `ScreenOK`, `ScreenOverlayTimed`,
`ScreenOverlayTextEntry`, `ScreenYesNoWithTimeout`, `ScreenDriverNotHireable`,
`ScreenReportBonusUnlocked`, `EBayBuyVehicleConfirm` and others.
- The constructor 0x4B07E0 sets the sound flag +0x1C4 = 1.
- Enter (vtable slot 5) 0x49CFA0 sets "shown" +0x1C3 = 1 and plays `overlay_on` when +0x1C4 is
  set.
- Leave (slot 10) 0x4936A0 plays `overlay_off` when +0x1C3 and +0x1C4 are set.
- `ScreenSDU` has its own enter 0x4A5930 (`overlay_on` at 0x4A5FD4, a3 = 1; `overlay_off` at
  0x4A5BD9) and hide 0x4942F0.
- All of them go through the wrapper 0x440E10, so a race plays `low_overlay_on`/`_off` (`ah_overlay_on`/`_off`
  at −4.4 dB).
- The pause screens themselves are not overlays. The race confirmations (`restart_race_confirm`,
  `retire_race_confirm`, `exit_race_confirm`, `restart_test_drive_confirm` and others in
  states.bin) are `ScreenYesNo`.

**The race pause sound [O for the absence, I for the reading].** FEMappings maps `low_pause` to
`ah_overlay_off` at −4.4 dB. No caller was found:
- the 19 code references to the string `pause` (0xCC1144) do not play it, and the string
  `low_pause` is not in the executable;
- states.bin has one `StateSFXTrigger` (vtable 0xCBACF8, enter 0x486E20 plays its `sfx`
  attribute through 0x440E10): `trigger_back_sfx sfx="back"`;
- the front-end animations' `sfx` events (handler 0x6BFCD0 plays the event's sample, a3 = 1):
  a byte scan of all 24 shipped .pssg files with `sfx` finds 362 events and 39 distinct samples,
  none named `pause` or `overlay_*`;
- across the whole installation `low_pause` appears only in FEMappings.bin.

So the shipped game appears never to play `low_pause`. The port keeps the screen whooshes on pause
open and close (§36, [I]).

**Port.**
- `hud_sound::overlay_cue(was, is)` gives `OverlayOn` when a popup opens in a frame and
  `OverlayOff` when it closes. It follows the frame's widget sound (the activate or back).
- The pause menu's confirmations (`Screen::Confirm`) play it. Yes then plays activate,
  `overlay_off`, and the menu's whoosh out.
- The post-race screens (stats, results, scoreboard, wreck) now also play the widget sounds
  (pill move, Yes/No move, activate, back) and the confirmation popup. `post_race::update`
  drains them to the race HUD sink. A confirmation answered with Yes plays `overlay_off` after
  the activate, before the race restarts or the event is left.

**Tests.** `confirmations_queue_the_popup_sounds` (pause_menu),
`steps_queue_the_widget_and_popup_sounds` (post_race), `hud_sound::tests`.

## 37. The listener as drawn this frame (backlog row 154, F1089)

**Owner report (Mac build 1546e211).** In the chase camera among several cars the engines sound
choppy, uneven and perhaps too high; the cockpit seems milder.

**Cause [O, measured in the port].**
- The car, tyre and collision sounds run in `Update` and read the root `ViewerCamera`. They read
  its `GlobalTransform`, which Bevy propagates only in `PostUpdate`, so it still held the previous
  frame's camera, while `drive_present` had already written this frame's `Transform`.
- The listener velocity (`ListenerMotion`, the camera's move over the frame time) was therefore
  the previous frame's move over this frame's time. At steady frame times the two agree; at
  uneven ones they do not. A camera moving at a steady 50 m/s with 8/17/12/25 ms frames (the
  120 Hz Mac, F958) read 16 to 156 m/s.
- The Doppler factor (§32) of every opponent follows the listener velocity, so their pitch jumped
  from frame to frame. Their distance gains and pans used the previous frame's position.
- Opponent engines and tyres were also heard at their last physics tick, not at the interpolated
  pose the camera follows, so their distance stepped once per tick.
- [I] The cockpit seemed milder because the player's own engine, which has no Doppler, masks the
  opponents there; the measured listener jitter was the same in both views.

**Fix.**
- The listener is the `ViewerCamera`'s `Transform` (`camera_pose`): the camera as drawn this
  frame. It is a root entity, so the `Transform` is its world pose.
- Live opponents' engines and tyres are heard at `Driving::shown_pose`, where they are drawn this
  frame. Replays keep the replay pose.
- This is the shared path for every car, track and camera.

**Evidence.** Autopilot races on the memory-race route, `effects = 0`, `GRID_AUDIO_TRACE=1`: one
`audio_listener` line per 300 frames with the listener speed's frame-to-frame step and the nearest
opponent's Doppler step. Medians are over the windows where the camera moves faster than 5 m/s.
The before runs used a build-only switch back to the old listener, removed before the commit.

| Run | Windows | Speed step p95 (m/s) | Windows with a step > 1 m/s | Doppler step p95 | Doppler step max |
|---|---|---|---|---|---|
| before, chase_close | 19 | 9.78 | 19 | 0.0268 | 0.120 |
| after, chase_close | 18 | 0.15 | 3 | 0.0008 | 0.015 |
| before, head-cam | 15 | 11.07 | 15 | 0.0261 | 0.106 |
| after, head-cam | 16 | 0.17 | 2 | 0.0007 | 0.016 |

- A Doppler step of 0.027 is a 2.7 % pitch jump between frames, and the largest was 12 %. After the
  fix the p95 is under 0.1 %.
- [I] The few remaining steps above 1 m/s are single frames, probably camera cuts and resets, where
  the camera does jump. They were not traced.
- Not covered: the "too loud" part of the report and the mixer cadence (row 72). The peak and
  level steps of the full mix are checked in the recorded runs of row 142 (§41). There is no
  Mac run yet; the unit test `the_listener_velocity_is_steady_at_uneven_frame_times` replays the
  Mac's frame pattern.

## 38. The Car listener ported (backlog row 142 item 3)

**Original [O, §21–§22].** The game keeps two listeners and 433AA0 assigns each group to one: the
player car's own groups (Exhaust, Engine, Turbo, Gearbox, PanelColl, Wheels, Skids,
Displacement, OtherMech) are positioned relative to the Car listener 43F7A0, and WorldColl, Crowd,
Ambience and the opponents (AI) relative to the camera listener 43F570. With d = camera − car,
43F7A0 sets:
- Chase camera: t = clamp((θ − π/6)·3/π, 0, 1), θ the angle between the camera's forward and the
  car's; orientation = slerp(car, camera, t); position = car + virt + t·(d − virt), virt the point
  at d's height and horizontal length straight behind the car. Behind a chase camera that looks
  along the car, the car's voices are heard from straight behind, so a camera swinging sideways
  does not throw the engine to one ear. Turned more than 60° from the car, the listener is the
  camera's.
- Detached and DetachedMultiCar outside EndOfRace: car + 0.25·d with the camera's orientation.
- Otherwise (Internal, Bonnet; trackside in EndOfRace): the camera.

**Before.** The port heard the player's engine, exhaust and tyres centred, and its collisions from
the car's centre with the camera's orientation [I, F529].

**Port.**
- `grid-app/src/car_listener.rs` reconstructs 43F7A0 (`car_listener`, with tests for the chase
  blend, the 60° hand-over, Detached and EndOfRace). `Listening::car_ear` applies it to the
  player car drawn this frame; `Listening::camera_ear` is 43F570.
- The player's engine voice mixes EngineBay and Exhaust in one source, so its gains are the two
  emitters' gains weighted by their group and distance levels (`speaker_pan::power_mix`) [I:
  OpenAL pans the two groups' sources separately; the mechanical one-shots in that voice share
  the pan]. Its distance terms use the Car listener's position.
- The player's tyres (one source at the car's centre; since §62 one per wheel), scrapes, hits and the damage loops of the
  car groups use the Car listener; the opponents and WorldColl keep the camera listener.
- Visible effect: chase and cockpit views keep the player's car centred (front/back on surround
  layouts); Detached views place it to the side the car is on, at a quarter of the camera's
  distance.

## 39. Track reverb zones ported (backlog row 142 item 1)

**Original [O static; RE report in local/audio/reverb-research/REPORT.md].**
- All 293 boxes in the tracks' `ambience_triggers.xml` are AMBIENCE_REVERB triggers. Their
  REVERB_SETTING names an `audio/effects.bin` preset (case differs between the two files: the
  lookup ignores case [I]). Parsing: 9193E0 → 917CB0 → 90D430/90D0F0.
- Once per race 0x90B2D0 attaches a 2 m query sphere to the player car's rigid body. Each frame
  0x9139C0 updates the overlaps, and 0x908A20 fires a trigger once when the car enters it. Leaving
  does nothing: the last box entered stays in effect. AI cars never trigger.
- 0x90DC80 → 0x434BD0 → 0x433840 → 0x43E460 sets the preset at once (no cross-fade).
  DefaultReverb is set at level load. Every frame 0x43E200 forces InCar while the audio camera is
  Internal and reapplies the zone afterwards (0x433900).
- 0xA306D0 → 0xA269B0 sends an EFX EAX reverb: GAINHF ← Treble, GAINLF ← Bass,
  REFLECTIONS_DELAY ← PreDelay, REFLECTIONS_GAIN ← Reflections, LATE_REVERB_GAIN ← Reverb,
  DECAY_TIME ← Decay, DECAY_HFRATIO ← Damping (dB as 10^(dB/20)). Frequency is never sent.
- The shipped Generic Software device (hardware_settings: software mixing, reverbs=1) has one
  effect slot. 0x4283C0 sends Exhaust, Engine, Turbo, Gearbox, Crowd, Ambience and AI through
  MainFilter, and the collision, wheel, skid, displacement and other-mechanical groups through
  InCarFilter, to GlobalReverb at the source's own gain and distance. Codriver, 3D speech, HUD and
  music stay dry.

| Preset | PreDelay s | Reflections dB | Reverb dB | Decay s | Damping | Bass dB | Treble dB |
|---|---|---|---|---|---|---|---|
| DefaultReverb | .0273 | −30 | −36 | 1.16 | .5 | −4 | 0 |
| VShapedValley | .0273 | −12 | −11 | 2.16 | .3 | −4 | 0 |
| ValleySide | .0273 | −20 | −22 | 1.16 | .5 | 0 | 0 |
| Tunnel | .0273 | −10 | +1 | 2.60 | .44 | −9.5 | −14.5 |
| WideUShapedValley | .0273 | −30 | −16 | 1.16 | .1 | −4 | 0 |
| BuiltUpTown | .0273 | −24 | −14.5 | .5 | .5 | 0 | 0 |
| SparseBuildings | .0273 | −26 | −22 | .5 | .3 | 0 | 0 |
| OpenPlane | .0273 | −22 | −25 | 3.16 | .4 | −4 | 0 |
| Forest | .0273 | −24 | −22 | 2.16 | .5 | −1.5 | −4 |
| InCar | .006 | −8.3 | −95 | 1.5 | .73 | 0 | −13 |

**Port.**
- `grid_tools::reverb` loads the presets and the zones, tracks the last box the 2 m car sphere
  entered (`Tracker`), and picks InCar for the cockpit camera (`effective`).
- `Reverb` is an EAX-style software reverb with the same parameters: early reflections after the
  pre-delay, then a four-line feedback delay network. The mid frequencies decay in Decay seconds
  and the 5 kHz band in Decay × Damping; the input is shelved by GAINHF and GAINLF [I: Creative's
  own software reverb is not in the game].
- Every 3D voice adds its pre-pan signal to one mono send bus (`voice_out::WET`). The reverb voice
  (`reverb_sound.rs`) renders it and spreads it over the layout's channels at equal power. HUD,
  speech and music do not send.
- A track without boxes plays DefaultReverb. The preset changes at once, as in the original.

**Names (docs/re/symbols.tsv).**
- 0x9193E0 `TriggerInstances_Parse`, 0x917CB0 `TriggerInstance_Parse`, 0x90D430 `TriggerMgr_AddAmbienceReverb`, 0x90D0F0 `AmbienceReverbTrigger_ctor`.
- 0x90B2D0 `TriggerManager_AttachCarPhantom`, 0x9139C0 `TriggerTester_UpdateOverlaps`, 0x908A20 `Trigger_Update`.
- 0x90DA50 `AmbienceReverbTrigger_Fire`, 0x90DC80 `ReverbTrigger_Fire`, 0x434BD0 `AudioTriggerBroadcaster_OnReverb`.
- 0x433840 `DSPManager_FindEffect`, 0x433900 `DSPManager_ReapplyReverb`, 0x43E460 `DSPManager_SetZoneReverb`, 0x42BF60 `DSPManager_ApplyEffectToDSP`, 0x43E200 `DSPManager_UpdateCameraDSP`, 0x464B50 `DSPManager_LoadPresets`.
- 0x4283C0 `AudioMgr_ConfigureDSPRouting`, 0xA306D0 `CMStreamEffect_Commit`, 0xA269B0 `CMStream_SetEffect`, 0xA24820 `CMStream_InitEFX`.

## 40. Speaker layouts and the general panner (backlog row 142 item 2)

**Original [O].** Every 3D voice gets a listener-space position (AL_SOURCE_RELATIVE off, the
listener set by 43F570/43F7A0, §21–§22) and OpenAL pans it. The game never asks for a channel
count: the device (Creative's OpenAL or the generic software device) pans to the speaker setup
Windows is configured for. HUD, speech and music are 2D (relative at the origin) and play from the
front pair.

**Port.**
- `grid_tools::speaker_pan::Layout` (stereo, quad, 5.1, 7.1 in WAVEFORMATEXTENSIBLE order).
  Stereo keeps `audio_mix::pan_gains` unchanged, so headphones and two speakers sound as before.
  The other layouts pan pairwise at equal power between the two speakers around the voice's
  azimuth (ITU-R BS.775 placement, quad at ±45°/±135°) [I: the device's own law is not in the
  game]. The LFE stays silent. Every layout keeps a voice's power at 2 (the stereo centre's 1²+1²),
  so a layout switch does not change loudness.
- bevy_audio opens the default device's default configuration (rodio `open_default_sink`), so
  `voice_out::device_layout` reads the same configuration's channel count through cpal 0.17.3 (the
  version rodio 0.22.2 uses). `[sound] speakers = auto | stereo | quad | 5.1 | 7.1` overrides it;
  `stereo` (also `headphones`) forces two channels. The phone is always stereo. `auto` with
  `hrtf = off` stays the default (owner, 2026-12-11, "Auto, HRTF выкл.", after the stereo A/B of
  listen test 3 had no problems); HRTF and the explicit multichannel layouts are opt-in.
- `voice_out::Out` interleaves one voice's frames in the layout's channels; the engine, tyre,
  collision, crowd and ambience voices pan through it. HUD and speech stay two-channel sources;
  rodio's channel conversion plays them from the front pair.

## 41. Recording the output (GRID_AUDIO_RECORD)

`GRID_AUDIO_RECORD=DIR` adds a silent recorder voice. Every voice adds its output frame to a
shared bus (`grid_tools::audio_bus`, 8192 frames, writers 1024 frames ahead of the reader), and
the recorder writes the sum to `DIR/drig-audio.wav` (32-bit float, the layout's channels,
48 kHz) [I: the sum of the voices before rodio's own mixer; the output device's conversion is not
included]. `DIR/drig-audio-geometry.tsv` holds one line per note, `frame kind values...`, the frame
on the recording's clock:
- `opponent right ahead distance`: an opponent car in the camera listener's space (m);
- `impact right ahead strength`: a collision voice started (listener space).
- `replay command`: a replay sound's command, except the per-frame levels (`replay_sound.rs`).

`tools/audio_spatial_check.py DIR` correlates the left/right balance with the nearest opponent's
side, checks front/back on layouts with rear speakers and the side of each impact, and prints the
p95 of the level step between 21 ms windows (choppiness).

## 42. Recorded check from the chase and cockpit cameras (backlog row 142 item 4)

Run: release grid-app built from the row 142 tree, one autopilot race per view and layout
(`tools/build_gate/memory-race.ini`, 4000 ticks, about 69 s each), `GRID_AUDIO_RECORD` on, and the
process muted at the Windows mixer (the recorder taps the voices before the device). Evidence:
`local/audio/row142/{stereo,5.1}/{chase_close,head-cam}/` (drig-audio.wav,
drig-audio-geometry.tsv, check.json, stdout.log). `tools/audio_spatial_check.py` per run:

| layout | view | opponents L/R r | side agrees | front/back | impacts decided | level step p50/p95/max dB |
|---|---|---|---|---|---|---|
| stereo | chase_close | 0.779 | 906/935 | – | 0/0 | 1.22 / 3.81 / 7.54 |
| stereo | head-cam | 0.691 | 882/985 | – | 5/6 | 1.08 / 3.49 / 6.16 |
| 5.1 | chase_close | 0.756 | 969/996 | 2101/2122 | 0/0 | 1.08 / 3.56 / 7.36 |
| 5.1 | head-cam | 0.701 | 951/1080 | 2356/2407 | 5/6 | 0.83 / 2.88 / 7.08 |

All four verdicts pass. Observations:
- An opponent's side matches the louder side in 89–97 % of the decided 21 ms windows, and on 5.1
  its front or rear in 97–98 %.
- 5.1 channel levels: in chase the centre carries most of the player's car (−8.3 dB against
  −18/−17 dB front pair, −27 dB rears), because the chase listener sits on the car's axis and a
  voice straight ahead pans to the centre speaker alone (§40). In the cockpit the rears rise to
  −20/−19 dB with the opponents behind. The LFE stays silent.
- Impacts: the measure is the rise of the whole mix's balance after an impact, so the engine and
  passing opponents can outweigh a quiet or nearly central impact. The checker decides only
  impacts at least 20° off centre and at least 0.05 strong, once per window [I: thresholds chosen
  on these four runs]. In chase every impact of the player's car arrives within about 10° of the
  centre (listener behind the car on its axis), so none is decided there. In the cockpit 5 of 6
  agree in each layout. The one miss in each run is a different impact, and the same impact
  agrees in the other run (frame 1581946 in 5.1 is lr −0.49 with an opponent closing at 14 m on
  the left; in stereo the same hit is lr +1.0). That is noise in the measurement. A stem that
  records the collision voices on their own would make this check exact.
- Choppiness (row 154): the level step between consecutive 21 ms windows has a median of about
  1 dB and a p95 of 2.9–3.8 dB in all four runs; chase and cockpit are alike. These recordings
  have no before-fix counterpart. Row 154's own evidence is the listener trace (§37).
- Not covered by the recording: Doppler and the treble filter. They are measured against the
  original's OpenAL backend in §44 (Doppler matches; the treble filter was corrected).

Reproduce: build the release grid-app, then for each view and layout write `settings.ini`
(`[sound] speakers = stereo|5.1`) and `camera.ini` into a data dir, set `GRID_AUTOPILOT=1` and
`GRID_AUDIO_RECORD=<dir>`, run a race with `--drive-ticks 4000` while muted
(`local/mute_grid.ps1`), then `py -I tools/audio_spatial_check.py <dir>`.

## 43. Optional binaural headphone mode, "3D headphones (HRTF)" (backlog row 142 item 5)

**Original [O].** None. The game's Generic Software device pans every 3D voice to plain stereo
(§40); EAX/HRTF processing would have come from Creative hardware drivers, not from the game.
This is a port-only option, off by default, so the default mix stays the original-like stereo.

**Switch.** `[sound] hrtf = on` in `settings.ini`, or Sound Setup → "3D headphones (HRTF)" in the
pause menu (saved with the other sound keys; it applies at the next race start, and the
row has the asterisk of such rows, docs/SETTINGS.md). Only a stereo output uses it: with `speakers = quad/5.1/7.1`, or `auto` on a
multichannel device, the log says `audio_output version=1 hrtf=ignored reason=not_stereo` and the
menu shows "(stereo only)". On start the log line is
`audio_output version=1 hrtf=on speakers=24 rate=48000`.

**Design** (`grid_tools::binaural`, own model, no third-party HRIR data:
`LICENSES/HRTF-model-NOTICE.txt`) [I: structural model, not a measured head]:
- `speaker_pan::Layout::Binaural` has 24 virtual speakers: 12 at ear height every 30°, 6 at
  +45° and 6 at −45° (every 60°, including straight ahead and behind). A voice pans pairwise at
  equal power inside a ring and crossfades between rings by elevation; the power stays 2, as in
  every layout (§40). Every voice that pans through `voice_out::Out::spatial` gets it: the
  opponents' engines and tyres, the player car's voices, impacts and scrapes, crowd and
  ambience. HUD and speech stay plain stereo; the reverb bed is plain stereo too.
- The voices add their 24 channels to one bus (`voice_out::BINAURAL`, `audio_bus`, 21 ms ahead),
  and one renderer voice turns the bus into the two ears, so the cost does not grow with the
  number of voices.
- Each virtual speaker has a fixed chain: directional bands (front +3 dB peak at 3.5 kHz, back
  −6 dB shelf at 5 kHz, above +5 dB at 8 kHz, below −4 dB shelf at 6 kHz), a pinna notch (−10 dB,
  Q 2.5, 8 kHz ± 2.5 kHz with elevation), Woodworth's interaural delay on the far ear (head
  radius 8.75 cm, at most 0.66 ms) and a Brown–Duda one-pole head shadow per ear (+6 dB facing,
  −20 dB treble at 150° from the ear axis). The ear sum is scaled by 1/√2, so a voice straight
  ahead is as loud at each ear as the stereo centre. A speaker silent for 1024 frames is skipped.
- Trade-offs [I]: a voice between two speakers of different delay gets a mild comb colouring
  (the usual virtual-speaker compromise); the binaural voices reach the device 21 ms later than
  in stereo (the bus latency), which a constant offset of every 3D voice does not make audible.

**Tests** (`grid_tools::binaural::tests`):
- `gains_keep_the_power_and_use_the_rings`: power 2 everywhere, the ring speakers chosen by
  elevation.
- `a_voice_on_the_right_reaches_the_right_ear_first_and_brighter`: the left ear lags by the
  Woodworth delay (±2 samples) and is more than 12 dB duller in the treble.
- `front_and_back_differ_in_the_treble_not_in_the_bass`, `elevation_moves_the_pinna_notch_and_lifts_the_8k_band`,
  `a_frontal_voice_is_as_loud_as_the_stereo_centre`, `idle_speakers_are_skipped_and_restart_clean`.
- `a_voice_circling_the_listener_turns_through_both_ears` (the recorded check below).
- grid-app: settings parse/save/read-back of `hrtf`, the pause menu row, and
  `voice_out::choose_output` (binaural only on stereo).

**Recorded check: an opponent circling the listener.** The test renders an engine-like voice (a
110 Hz saw plus noise) that circles the listener once in 6 s at ear height, clockwise from
straight ahead; `GRID_BINAURAL_CIRCLE=FILE.wav` writes it (16-bit stereo, 48 kHz; the 2026-12-02
render is `local/audio/hrtf/circle.wav`). Per 30° sector, right-minus-left treble level (second
difference) and the treble share of the total [O, test output]:

| azimuth | 15° | 45° | 75° | 105° | 135° | 165° | 195° | 225° | 255° | 285° | 315° | 345° |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| treble R−L (dB) | +8.0 | +27.3 | +28.9 | +28.1 | +28.0 | +8.5 | −8.6 | −28.0 | −28.0 | −28.8 | −27.3 | −7.9 |
| treble share (dB) | −3.7 | −1.2 | −0.1 | −1.0 | −4.8 | −9.0 | −9.0 | −4.8 | −1.2 | −0.1 | −1.2 | −3.7 |

The picture is mirror-symmetric, the near ear leads on each side, and the same side angle is
5.3 dB brighter in front (15°/345°) than behind (165°/195°). The broadband level difference is
only about 2 dB because the 110 Hz fundamental is hardly shadowed, as on a real head. Straight
front/back at 3–9 kHz differs by 4.95 dB (4.29 dB at ±30°), the bass by 0.01 dB.

**CPU cost** (`binaural_cost`, ignored test, release profile, 480 000 frames per case, one
thread; 2026-12-02) [O]:

| machine | one voice (2 speakers) | all 24 speakers |
|---|---|---|
| desktop i7-12700 (gpu lock, exclusive) | 32.5 ns/frame, 0.16 % of a core at 48 kHz | 187.3 ns/frame, 0.90 % |
| phone 2304FPN6DC, SM8550 (arm64 test binary over adb, core not pinned) | 104.2 ns/frame, 0.50 % | 462.7 ns/frame, 2.22 % |

The cost is that of the renderer voice only (the voices themselves just pan to 24 gains instead
of 2), and it is bounded by the 24 speakers whatever the number of cars. [I] At about 2 % of one
phone core in the worst case the mode stays available on Android too, off by default like on
desktop. The circling test passes on the phone as well.

Reproduce: `cargo test --release -p grid-tools --lib binaural_cost -- --ignored --nocapture`
(through `tools/build_lock.ps1 -Gpu -Exclusive`); on the phone, build the same test binary with
`cargo ndk -t arm64-v8a -P 31 test --release -p grid-tools --lib --no-run`, push it to
`/data/local/tmp` and run it with the same filter.

## 44. The original OpenAL backend measured: Doppler and the treble filter (2026-12-02)

Probe: `tools/probe_openal_backend.cpp` (32-bit, `tools/build_openal_backend_probe.cmd`) drives
the original's own OpenAL stack and records only its own output by WASAPI process loopback;
`tools/analyse_openal_backend_probe.py` analyses it. Evidence:
`local/audio/backend-probe-20261202/` (capture.wav, schedule.tsv, probe.log, analysis.log,
results.json, passby_50*.csv).

**Setup [O].** `C:\Windows\SysWOW64\OpenAL32.dll` 6.14.0357.24 (SHA256 C44DC092…C770CAF) with
wrap_oal.dll 2.2.0.7 (SHA256 1945EF43…0E26E4): device "Generic Software", AL 1.1,
ALC_EXT_EFX 1.0, 44100 Hz mix, 40 Hz refresh. Sources relative, no distance model, Doppler
factor 0 (the game computes pitch itself, §32); mono16 buffers at 40 kHz like the engine banks.
The capture ran at about −30 dBFS (muting the probe's own session silences the loopback too);
54.9 s, no discontinuities, no AL errors.

**Treble filter (AL_FILTER_LOWPASS).** The GAINHF values are those the game's distance chain
(41DE10 → A25D90/A27780, §35) gives at 0–25 m, plus fixed values; dB relative to the unfiltered
reference [O]:

| GAINHF | 1 kHz | 2 kHz | 5 kHz | 10 kHz | 15 kHz | old port shelf at 10 kHz |
|---|---|---|---|---|---|---|
| 0.841 | −0.11 | −0.24 | −1.52 | −3.89 | −5.54 | −1.44 |
| 0.552 | −0.44 | −1.36 | −5.18 | −9.53 | −11.84 | −4.95 |
| 0.345 | −1.22 | −3.45 | −9.27 | −14.30 | −16.76 | −8.83 |
| 0.202 | −3.02 | −6.86 | −13.90 | −19.19 | −21.70 | −13.12 |
| 0.109 | −6.54 | −11.65 | −19.25 | −24.63 | −27.16 | |
| 0.053 | −12.01 | −17.73 | −25.54 | −30.90 | −33.45 | −23.02 |
| 0.1 | −7.15 | −12.37 | −20.01 | −25.40 | −27.92 | |

Every 5 kHz value is 20·log10(GAINHF) within 0.1 dB. Fits over 100 Hz–16 kHz, 13 segments: the
port's old 5 kHz cookbook shelf RMS 5.60 dB, max 16.95 dB; the one-pole low-pass with
|H(5 kHz)| = GAINHF and no free parameter RMS 0.106 dB, max 0.499 dB (a free fit only reaches
0.104 dB, the best cookbook shelf 0.76 dB). [I] Generic Software's EFX low-pass is therefore
y = (1−a)·x + a·y₋₁ with a = ((1−g²c) − √((1−g²c)² − (1−g²)²)) / (1−g²), c = cos(2π·5000/fs): a
true low-pass that also cuts the mids of a distant car (−12 dB at 1 kHz for GAINHF 0.053).

**Fixed:** `audio_mix::Lowpass` is now that one-pole, with c from the port's 48 kHz mix rate
(within 0.03 dB of the 44.1 kHz curve up to 5 kHz, −0.29 dB at 16 kHz). Test
`lowpass_matches_the_measured_generic_software_filter`.

**Pitch and Doppler (AL_PITCH) [O].** Ratios are exact (0.00–0.01 ppm for pitch 0.5–1.25,
+33.7 ppm at 2.0; a common −51.9 ppm clock offset). A pass-by at 50 m/s, 5 m off the line, with
the game's Doppler formula sent every 1/60 s: 241 updates, pitch 0.873–1.170, applied as
unsmoothed steps at the output latency (84 ms; staircase fit RMS 5.6 cents, period 16.667 ms).
[I] The port's model (rate read every 64 frames at 48 kHz, linear, no glide) differs from the
original's curve by RMS 1.02 cents at 50 m/s and 0.27 cents at 25 m/s: Doppler matches, no change.

**Resampler [O, not ported].** Generic Software converts 40 kHz straight to 44.1 kHz by linear
interpolation: −1.8 dB at 10 kHz and −4.1 dB at 15 kHz at pitch 1 (−3.0/−6.7 dB at pitch 0.8),
plus images (−9 dBc for a 15 kHz partial at pitch 1.25). The port's 48 kHz path keeps the
treble (+0.15/+0.02 dB at pitch 1). This is a property of that output device (Creative hardware
or another OpenAL device would differ), so it is documented, not ported [I: as the rule against
porting hardware-dependent behaviour, F320].

## 45. The 120-voice pool and voice stealing ported (leftover audit L24)

2 December 2026, Claude Code (spatial-audio-q4). Static analysis through `tools/re/grid_re.py`
(master project, read-only); no decompiled code in the repository. Tags: [O] read in the binary,
[I] inferred. Completes §25's voice-pool paragraph and corrects two points in it.

**The original [O].**
- Pool: 120 channels with software mixing (43EC80, §25). A VoiceManager (0xE50258) owns the voices.
  Each voice has a priority +0x40 set once at start (StartVoice A32120, positional one-shot A32360,
  non-positional A325C0, raw stream A32790, streamed A329B0); nothing changes it later.
- Group cap: every mix group has MaxImportantVoices +0x20 = 50 (433AA0, all 21 groups). A start with
  priority 1 or 2 in a group that already has 50 such voices is demoted to 0.
- Rank: every update A23F10 refreshes +0x70 = ftol(+0xCC × 1000), where +0xCC (A23B70) is the voice's
  full level in dB: owner volume +0x14 (−48..0) + group level + distance and direction term, clamped
  to −96.3..0 (−96.3 beyond the maximum distance). A held loop at −47 dB ranks as quiet.
- Update A32B70: the waiting list is the voices started since the last update (state 0 never
  survives an update), capped at the pool size, shell-sorted (A32DE0) by A23530: higher priority
  first, then higher +0x70. Each binds to a free channel (A23630); with none free, A31E30 returns the
  FIRST playing voice in pool-slot order that the waiting one outranks (higher priority, or equal
  priority and higher +0x70) and A23730 hands its channel over. A waiting voice with no victim is
  destroyed ("can't find anything less important"). Nothing waits across updates; there is no
  virtual voice. Correction to §25: the victim is the first outranked voice in pool order, not the
  lowest-ranked one.
- A stolen voice is destroyed in the next pass (A241C0 clears the owner's handle slot, A318E0
  attached it). Owners test the handle, not a playing flag.
- Streams (IsStreamed, bank ≠ 0x2FED) never steal ("no free channels to play stream") but can be
  stolen.

**Priorities per sound [O].** Player / other cars where they differ.

| Sound | Priority | Where |
|---|---|---|
| Engine layers (12 voices per car) | 1 / 0 | 4223D0 overwrites the ctor's 2 (4142B0) |
| Tyres (roll, peel, slide, skid, scrub) | 1 / 0 | 413E50 |
| Gear whine | 2 / 0 | 43B346, 416A70 |
| Turbo spindle, hiss; backfire; clunk | 1 | 44D560, 44D6D0, 451260, 4511E0 |
| Turbo dump/pip, scrape loop, part and glass sounds, damage sounds | car-audio +0xA3C4: 1 / 0 | 44D840, 453710, 43BB10, 454430… |
| Kick-ups, displacement, suspension damage | 0 | 4443D0, 4486E0, 453DA0 |
| Car-to-car contact, crash impact | 2 | 43CB70, 43CD00, 4535A0 |
| World and prop collisions | 1 | 43BE90, 43DDD0, 454D60 [I: identity] |
| Ambience emitters, crowd | 0 | 411750, 4496A0 |
| Replay collisions | 1 | 436300 |
| Speech, HUD, front end, music | 2 | 435890, 442B30, 43E770, 44AD80 |

**Who asks again after losing [O].** Engine: 436F90 restarts any of the twelve layers whose handle is
empty, every tick. Roll, slide, peel and scrub: every tick while their condition holds. Skid: only on
the next surface change (44FE60). Whine: only on the next gear change (4378A0). One-shots: never.
[I] A 12-car race asks for about 270–400 voices (12 engine layers per car, 8–30 tyre voices, the
mechanical sounds, ambience and crowd), so the pool is full most of the race and the quiet layers of
distant opponents lose.

**Port.**
- `grid_tools::voice_pool::Pool`: the 120 channels, the group cap, the rank, the sort, the
  first-outranked-in-pool-order steal and the drop, with unit tests for each rule.
- `grid-app` `voice_pool::VoicePool` (a resource; one update per frame in `Last`): owners hold
  loops every frame at their full level and start one-shots with their length. Its verdicts reach the
  owners next frame: a held loop sounds while it holds a channel or has not been decided yet; a held
  loop not refreshed for 0.5 s frees its channel; a one-shot frees its channel when it ends.
- Engines: each car's decoder publishes its twelve layers' full levels (+0x70) and gets back a mask;
  a masked layer is silent and returns when the pool gives it a channel again (436F90's restart).
- Tyres: every sounding voice is held (player 1, opponents 0, the opponents in the AI group); a
  kick-up starts as a one-shot; a skid that lost its channel stays silent until its next start.
- Collisions: every one-shot waits one frame for the pool's verdict and is sent to the audio
  thread only if granted (contacts and crash impacts 2, landing 1, displacement 0, glass and
  the player's damage sounds 1 / 0, replay collisions 1); the scrape and damage loops are held and
  play silent while they have no channel.
- The log line `voice_pool version=1 updates=… peak_requests=… full_updates=… stolen=… dropped=…`
  (cumulative, every 3600 updates and at a scripted exit) counts the pool's work per sound kind;
  its `stolen_engine_db={a,b,c,d}` splits the stolen engine layers by their full level (≥ −30,
  −30…−45, −45…−60, < −60 dB; §48). `voice_pool version=1 event=full` marks the first update
  with more requests than channels; `event=off` marks a developer run with `GRID_VOICE_POOL=0`
  (every voice plays, for A/B recordings).
- Differences [I]:
  - A restarted original voice begins at its sample start; the port keeps the engine layer's
    cursor running, so a returning layer comes back in phase.
  - The port decides once per rendered frame, the original once per VoiceManager update; one-shots
    therefore start one frame (≤ 17 ms at 60 FPS) later than before.
  - World collisions in the port's contact stage take priority 2, not the original's 1.
  - Ambience, crowd, the gear whine and the mechanical sounds take no channel from the port's pool:
    they are a few voices and sound as before.

## 46. Impact sounds measured against the original (leftover audit L23)

2 December 2026, Claude Code (spatial-audio-q4). Measured output, not static analysis. Original: six
WASAPI process-loopback captures of the unpacked grid.exe in a mirror copy (Race Day, Touring Cars,
Chevrolet Lacetti, Donington Park GP, 12 cars, the player starting 12th; keyboard driving; speech
off except the first capture; float32 48 kHz; raw files under ignored `local/audio/l23-original-20261202/`).
Port: the row 142 stereo recordings (§42; Donington route 0, 11 opponents, grid 12, `head-cam` and
`chase_close`). Both go through the same analyser (machine-local `analyse_impacts.py`): mono downmix,
the bed below 1 kHz, the band above 2 kHz, onsets as 5 ms rises of the high band (strict 6/8 dB, loose
3/5 dB), dips as 10 ms RMS against the median of the second before a hit.

| Item | Original [O] | Port [O] | Verdict |
|---|---|---|---|
| Start with the pack, 3 impacts at once (F490) | strict 0 onsets (4 starts, speech off); loose 0.18–0.59/s, at most 2 per 50 ms, 3 per 100 ms | 5–20 s: strict 0–1; loose 0.13/s (head-cam, 1/50 ms, 2/100 ms) and 0.6/s (chase_close, 2/50 ms, 4/100 ms) | Same: contacts in a start make no transient that stands out; the port's limit keeps bursts inside the original's range |
| Light hits | bed dips −1.6 to −4.3 dB, never below pre−6 dB for more than 0.03 s, back within 3 dB in 0.14–0.35 s | three light hits (strength 0.24–0.38): bed −1.1 to −5.4 dB, 0 s below pre−6 dB, back in 0.04–0.34 s | Same |
| Hard hits, Crashed duck (F496) | four wall hits: high band +9.6 to +10.4 dB, full band +5.7 to +9.3 dB, the impact's band above 2 kHz 0.6–4 dB under the engine bed; no visible dip (bed minimum −1.6 to −4.3 dB) | no hard hit in the port recordings | Not settled, see below |
| Gravel kick-ups (F498) | no distinct transient: the band above 2 kHz rises at most 2 dB; loose onset rate at the asphalt level | no port gravel recording | Not settled |
| Grass kick-ups (F498) | not captured (keyboard driving got stuck) | not recorded | Not settled |
| Replay sound (row 65) | collision sounds play in the instant replay (two replayed wall hits, +9.7/+7.7 and +11.0/+8.0 dB, 14.6 and 16.0 s after the live ones) | the port replays its collisions (§45 priority 1) | Same |
| `wrap_oal` resampler (row 72) | §44: Generic Software resamples 40 → 44.1 kHz linearly, −1.8 dB at 10 kHz, −4.1 dB at 15 kHz | the 48 kHz path keeps the treble (+0.15/+0.02 dB) | Differs by output device; documented, not ported (§44, F320). Whether the port's engine still sounds "artificial" is checklist point 1 (§47) |

**The duck [I].** §13.1 reads a 24 dB drop for about 0.05 s and a 0.15 s return when the player's hit
passes the hard collision's minVel. In a mixed recording that would hold the bed below pre−6 dB for
about 0.16 s. The original's four hard hits never do (0–0.03 s), including the straight run into the
Redgate tyre wall after twelve seconds of full throttle. Two readings fit: the hits stayed under minVel
(no telemetry gave their speeds), or the impact sample's own low end fills the ducked bed. The
captures cannot tell them apart, so the port keeps §13.1 and the question goes to the owner's
listening checklist (§47).

**Kick-ups [I].** The original's gravel adds at most 2 dB above 2 kHz and no separate clicks. The
port's kick-up is a one-shot per wheel with the surface's gain (gravel ×6, F498). Whether its rate and
level stand out more than the original's needs a port gravel and grass recording with matched speeds;
until then it goes to the owner's checklist too.

**Limits.** No telemetry for hit speeds; the original's thresholds sit near its texture (gear changes,
skids and speech also make onsets). Keyboard driving did not reach steady speeds on grass.

## 47. The owner's listening checklist (Q4 and leftover audit L23)

Everything that measurement could settle is in §42–§46. These five points need ears. The clips are
machine-local in `local/audio/checklist/` of the spatial-audio-q4 worktree (the original's clips are
cut from the §46 captures and raised about 39 dB to a −1 dBFS peak; never shared). The launch lines
use a build that has F1127 and §45: the next playable release, or now the worktree's
`target\release\grid-app.exe`. `--settings FILE` applies one of the prepared `.ini` files on top
of the normal settings and does not change them.

1. **Stereo, the default mix.** Play `original-start-pack.wav`, then `port-stereo-start.wav`
   (Donington, 12 cars, start from the back). Then race once with `--settings …\stereo.ini`.
   Listen: does the port's engine still sound "artificial" next to the original (row 72)? Do the
   opponents sit left and right as their cars do, and does the pack at the start sound as busy, no
   more and no less, as in the original (F490, the voice pool §45)?
2. **5.1 or 7.1, only if the PC has a surround system.** Race with `--settings …\5.1.ini` (or
   `7.1.ini`), or play the six-channel `port-5.1-start.wav`. Listen: a car behind you comes from the
   rear speakers, the player's engine stays at the front, and the overall loudness matches stereo.
3. **3D headphones (HRTF), headphones only.** Play `hrtf-circle.wav` (one opponent circling the
   listener). Then race with `--settings …\hrtf.ini`, or switch Sound Setup → "3D headphones (HRTF)"
   in the pause menu (from the next race). Listen: front and back are distinct; a car passing behind
   does not jump through your head; nothing sounds hollow or tinny compared with plain stereo. Say
   whether the option is worth keeping.
4. **A hard crash.** Play `original-hard-hit-redgate.wav` (straight into the Redgate tyre wall at
   about 4 s). Then in the port, Donington, run straight into the same wall at full speed. Listen:
   in the port the engine drops out for a moment on a hard hit (the Crashed duck, F496); in the
   original's recording no drop is visible (§46). Say whether the port's drop sounds wrong.
5. **Gravel and grass.** Play `original-gravel.wav` (into the Redgate gravel and stuck in it). Then
   in the port run wide onto gravel and onto grass at speed. Listen: the original adds a soft hiss
   and no separate clicks; do the port's stones (F498) stand out more?

Replay sound (row 65) and the resampler (row 72, §44) need no separate point: the original's replay
plays its collisions, as the port's does, and the resampler is a property of the output device.

## 48. Are the pool's engine cuts audible? (2026-12-03, row 154)

The pool (§45) cuts and restarts quiet opponent engine layers all the time: in a 12-car race the
requests exceed the 120 channels in every update (peak 185), and about 5800 engine layers are
stolen in the first minute. Before §45 landed, the owner asked whether row 154 (choppy engine
sound in traffic, chase camera) is fixed. So these cuts were measured, not judged by ear.

- **Method [O].** Three recordings of the same race, all from the same build: Donington route_0,
  11 opponents, chase_close, autopilot, 4000 ticks, stereo, HRTF off, muted output
  (`local/scratch/l24/pool_race.ps1`). The developer switches are `GRID_VOICE_POOL=0` (pool
  off, every voice plays) and `GRID_VOICE_FADE_MS=0` (hard cut). The analyser is the
  machine-local `local/scratch/l24/clicks.py`; it works on the mono downmix.
  - *Steps:* the second difference of the waveform above K × the median 10 ms RMS of the
    surrounding 110 ms, at K = 6 and K = 10. Events closer than 2 ms merge.
  - *Block-phase share:* the share of steps that fall in the 12 busiest sample phases (±3) of
    the mixer's 768-sample block. The mixer changes a layer's gain only at its block start, so
    cut steps pile up there. Chance is 11 %.
  - *Dips:* 2 ms RMS windows 3 dB or 6 dB below the median of the ±10 ms around them.
- **Fade length at a cut and a restart.** Before this change: 0 samples. The mask set the
  layer's gain to 0, or back to full, at the start of its 16 ms block. Now each layer has a
  linear fade of 240 samples (5 ms at 48 kHz; `MASK_FADE`, per sample in
  `engine_audio_continuous::Mixer`). In the unit test, the loudest layer of a mid-rev mix
  (amplitude 0.029) has a hard-cut step of 0.013 and a faded step of 0.0004. With every voice
  playing, the output is identical to the old mixer's.
- **Results [O]:**

  | Recording | K6 steps/min (5–20 s; 40–69 s) | K10 steps/min | Block-phase share (K6) | 3 dB dips/min | 6 dB dips/min |
  |---|---|---|---|---|---|
  | Pool off | 768; 643 | 24; 22.8 | 0.21; 0.17 | 4112; 3377 | 692; 517 |
  | Pool, hard cut | 856; 563 | 24; 24.8 | 0.19; 0.19 | 3684; 3449 | 700; 418 |
  | Pool, 5 ms fade | 836; 602 | 28; 22.8 | 0.19; 0.18 | 3632; 3403 | 532; 470 |
  | Original, start pack (§47 clip, 15 s) | 280 | 48 | 0.31 | 3384 | 344 |

  - The differences between the three port runs are within run-to-run variation, for both
    segments and every measure.
  - The block-phase share is about the same with the pool off (0.17–0.21) as with it on. The
    steps that remain are in the engine sound itself, not at the cut points.
  - Where the stolen layers sit, by level (`stolen_engine_db`, 7408 stolen in two minutes):
    108 at ≥ −30 dB, 767 at −30…−45 dB, 3100 at −45…−60 dB and 3433 below −60 dB. So 88 % of
    them have a full level (the pool's rank level: distance, cone and layer gain, +0x70) below
    −45 dB.
  - The original's whole Redgate start captures (c1, c2; 150 and 80 s, mostly quiet at −59 dB
    RMS) give 64 and 71 K6 steps/min and 13 and 15 K10 steps/min.
- **Interpretation [I].** The pool's cuts are not audible. They make no measurable difference to
  steps or dips, and nearly all of the layers they take are already far below the player's engine.
  The port's K6 rate is about 2–3 times the original start pack's with or without the pool, while
  its K10 rate is about half. So the port has more small discontinuities, which belong to row
  72's mixer and resampler, not to the pool, and fewer large ones. Row 154 (F1089) is not changed
  by §45.
- **Decision.** The pool stays in the default path. The 5 ms fade stays as the default because it
  removes the step a single cut makes, at no measured cost. No hysteresis on the cut threshold:
  the original's engines re-request a lost layer every tick (436F90) and thrash in the same way.
  Hysteresis would change which voices play compared with the original, and the measurement gives
  no reason for it.

## 49. The owner's first HRTF listening test: gain, DC, the camera filter and the voice log (2026-12-08, row 142 follow-up)

The owner's first listening test of the headphone mode (§43) on Milan failed: constant low
vibration and hiss, choppy and torn sound, hits, braking and revving while standing still in
the last 30 s with no car near, and no difference between the cockpit and outside cameras.
This section measures each complaint against the original, fixes the shared causes, and adds a
voice log so that a recording can say which voice made which sound.

- **Measures.** `tools/audio_health_check.py` gives per-window peak, the share of samples over
  full scale, RMS, the slow DC (50 ms mean) and dropouts. `tools/audio_voice_check.py` matches
  the recording's energy to the voice rows (below). The original's captures are §46's l23 clips
  (machine-local), read at scale 100.
- **The owner's recording [O]** (144 s, HRTF on, `local/audio/owner-hrtf-milan`):

  | Window | Peak | Over full scale | RMS dBFS | DC |
  |---|---|---|---|---|
  | Racing, 10–100 s | 1.73–3.46 | 0.3–5.0 % | −10.2 … −5.9 | 0.06–0.29 |
  | Standing, 110–144 s | 0.34–0.73 | 0 | −24.1 … −18.8 | 0.010–0.016 |
  | Original c1, c2, c6 (whole clip) | 1.01–1.02 | 0.001 % | −16.1 … −17.5 | 0.03–0.05 |

  Band levels (RBJ filters, 20–40 s, dB): the port is about 6 dB hotter than the original in the
  full band and below 150 Hz, and not hotter above 6 kHz (owner −9.1 full, −17.3 at 40–150 Hz,
  −36.7 above 6 kHz; original c1 −15.4, −25.7, −35.4).
- **Interpretation [I].** The "hiss" and the "torn" sound are clipping: up to 5 % of the samples
  are over full scale, which the device clamps, and the clamping adds the broadband buzz the
  high bands do not show as extra level. The "low vibration" is the DC and the bass excess: the
  slow mean reaches 0.29 (six times the original's) and the 40–150 Hz band is 8 dB up.
- **Causes and fixes (shared paths, every track, car and layout):**
  - *Centre gain.* The original pans a centred voice at −3 dB on each side (§44); the port
    played it at 0 dB. `speaker_pan` now uses the −3 dB centre for every layout.
  - *Equal-power panning in the HRTF bus.* The binaural renderer's virtual speakers summed
    equal-power gains, so low frequencies, which add in phase at both ears, came out up to 3 dB
    hot. `binaural` now pans linearly between the virtual speakers.
  - *DC.* Every 3D and bed voice now has a 10 Hz one-pole DC blocker (`audio_mix::DcBlock`,
    0.6 dB at 25 Hz, nothing above 60 Hz), and the master stage has one on each channel.
  - *No master stage.* The voices summed in the device mixer with no master gain, so loud
    moments went over full scale in every layout and the device clamped them. Every layout
    (stereo, quad, 5.1, 7.1 and the headphone mode) now ends in the same master stage
    (`voice_out::master`): the voices add their frames to a master bus and play silence, and
    one master voice plays the sum through the DC blocker and a linked look-ahead true-peak
    limiter (`audio_mix::Limiter`): ceiling −1 dBTP (0.891), true peak estimated by
    Catmull–Rom interpolation at ¼, ½ and ¾ between samples, 1.5 ms look-ahead, gain the
    moving average of the look-ahead minimum, 100 ms release. No sample can pass the ceiling,
    the gain has no steps, and below the ceiling it does nothing. In the headphone mode the
    renderer's two ears are one stereo voice on that bus. The bus adds 21 ms of output
    latency (its LATENCY of 1024 frames) [I]. With GRID_AUDIO_RECORD the stage writes a
    `master GAIN_DB PEAK_IN` row per half second, and `audio_voice_check.py` reports the
    deepest reduction (`limiter_db=`).
  - *No camera filter.* The original's InCar filter (0x43E200, once per frame) was not ported. It
    sets the Treble of two filter groups (0x4283C0): with the cockpit camera MainFilter (engines,
    crowd, ambience, opponents) takes the InCar preset's Treble (−13 dB) times the window factor
    (0x410600: 0.6 rear, 0.7 rear sides, 0.5 front, 0.7 front sides, multiplied over the smashed
    windows, car +0x5B88), and InCarFilter (collisions and the player's wheels) half of that;
    any other camera takes a quarter of the zone preset's Treble (0 in most zones, −3.6 dB in a
    tunnel). The applied value moves half way to the target each frame. Each voice's direct path
    gets AL_LOWPASS_GAINHF = 10^(Treble/40) from its group (0xEBEE28 offset by the voice's filter
    bit, A27780); the reverb send stays unfiltered [I]. Ported as `audio_mix::CameraFilter`, run
    by `reverb_sound::track`, applied per voice by `voice_out::Out::group`.
- **Standing still.** While the owner stood still the opponents were 543–1330 m away, and no
  impact rows were logged after 105 s, yet the recording has +5–6 dB bursts at 110–111 s and
  120–123 s. The old recording logs only the opponents and the impacts, so it cannot say which
  voice made them (`audio_voice_check.py` gives NO_DATA there). Distance culling holds for the
  voices that log a distance: engines are silent beyond 175 m, tyres beyond 50 m, and the mech
  sounds inside the engine mixer beyond their bank's 4–40 m (`audio_mix::distance_db` returns
  none at the maximum distance, A23B70).
- **The voice log.** With GRID_AUDIO_RECORD every voice writes rows to the recording's geometry
  TSV: `voice_start ID LABEL`, every half second while it is audible `voice ID LABEL CAR
  DISTANCE MAX_DISTANCE ENERGY_DB PEAK DC` (ENERGY_DB after its gain, pan, DC blocker and camera
  filter, summed over its channels; CAR 0 is the player, −1 no car), and `voice_stop ID`. A
  culled or silent voice writes no `voice` rows. `audio_voice_check.py` splits the recording into
  half-second windows, sums the logged energy, and fails a window whose sound is more than 3 dB
  above what the logged voices explain, or any voice beyond its maximum distance that still has
  energy above −80 dB. In the headphone mode the 3D voices feed the renderer, so the renderer's
  row stands for them. Limits: one row per voice, not per sample (the engine voice carries its
  mech layers, the collision voice its one-shots), and no bank or sample name yet.
- **The voice log's distance.** An engine voice is culled per emitter (exhaust and engine bay,
  up to 4 m from the car's centre), a tyre voice per wheel, so a row carries the nearest
  emitter's distance, the one the level is culled on. A row's energy covers the half second
  before it, so the far check counts a row only when the voice's previous row was beyond the
  maximum too. Logging the car's centre instead gave false far rows at 176–183 m.
- **A/B after the fixes [O]** (build 85109d2a; muted, 11 opponents, autopilot on Donington
  route 0 for 4000 ticks, standing still on the Milan grid for 6000 ticks; recordings under
  ignored `local/audio/hrtf-ab-85109d2a/`):

  | Run | Peak | Over full scale | RMS (0.5 s) max | DC | Voice check |
  |---|---|---|---|---|---|
  | stereo, head-cam | 1.24 | 0.023% | −13.4 dB | 0.031 | PASS (28 coherent windows) |
  | HRTF, head-cam | 1.07 | 0.010% | −12.4 dB | 0.018 | PASS |
  | stereo, chase | 1.62 | 0.386% | −10.8 dB | — | PASS (10 coherent) |
  | HRTF, chase | 1.09 | 0.014% | — | 0.017 | PASS |
  | HRTF, standing (Milan) | 1.01 | 0 | −14.8 dB | — | PASS |
  | stereo, standing (Milan) | 1.35 | 0.049% | — | 0.022 | PASS (10 coherent) |

  The owner's recording peaked at 3.46 with 0.3–5% of the samples over full scale and DC up
  to 0.29. In that build what was left over full scale fell in the first 10 s, the grid start.
- **A/B with the master stage [O]** (build cdd4bd35, same runs; `local/audio/hrtf-ab-cdd4bd35/`).
  Every run has its peak at 0.89 (−1 dBFS) and no sample over full scale. `limiter_db` is the
  master's deepest gain reduction; "start" is the first 10 s.

  | Run | Peak | Over | RMS max | DC | Clicks/s | Limiter, start | Limiter, rest | Voice check |
  |---|---|---|---|---|---|---|---|---|
  | stereo, head-cam | 0.89 | 0 | −13.2 dB | 0.018 | 5.7 | 0 | −3.4 dB at 25.8 s | PASS (29 coherent) |
  | HRTF, head-cam | 0.89 | 0 | −12.8 dB | 0.014 | 0.1 | −2.1 dB | −2.8 dB at 16.8 s | PASS |
  | stereo, chase | 0.89 | 0 | −12.3 dB | 0.009 | 0.1 | −5.5 dB at 5.3 s | −2.4 dB | PASS (10 coherent) |
  | HRTF, chase | 0.89 | 0 | −11.6 dB | 0.010 | 0.1 | −4.9 dB at 5.8 s | −2.2 dB | PASS |
  | HRTF, standing (Milan) | 0.89 | 0 | −14.7 dB | 0.012 | 0.2 | −1.3 dB | −0.2 dB | PASS |
  | stereo, standing (Milan) | 0.89 | 0 | −13.2 dB | 0.010 | 3.0 | −3.8 dB at 4.3 s | −0.2 dB | PASS (10 coherent) |

  The limiter reduces more than 0.1 dB in 1–15% of the half seconds, all of them in the first
  27 s (the start and the first corners); after that it stays at 0 dB. The stereo click rates (5.7 and 3.0 per second) were the same before the
  master stage (5.9 and 1.6 on 85109d2a) and are absent in the HRTF runs, so they come from
  the stereo voice mix, not the limiter [I]; they are open.
- **Coherent grid engines [O].** At the start, eleven opponents with the same engine bank idle
  at the same RPM. Their voices add in phase, 9–10 dB above the sum of their energies (the
  checker's `coherent` windows). Before the master stage that was what went over full scale in
  stereo. The limiter now catches it: at the start it turns the whole mix down by up to 5.5 dB
  (stereo chase, input peak 1.67) and 3.8 dB (stereo standing), for 5 s out of the first 10,
  and nothing reaches full scale. It hides the overs, not the stacking: the stacked idle still
  sits 9–10 dB above the energy sum, and the rest of the mix ducks with it while it lasts.
- **The original detunes the opponents (row 216) [D].** The engine constructor 0x4223D0 gives
  every AI car's engine a constant pitch offset, `(rand() % 200)·0.001 − 0.1`, at engine +0x30C
  (four stores, one per voice setup), and the player's engine 0. The voice update 0x415500 adds
  it to the pitch of all four voices (idle, on, off, rev) before the clamp to 0.5–2.0. So two
  AI cars of one model at one RPM differ by up to ±10 % in pitch and their loops drift apart
  within a fraction of a second. The offset is drawn once per car at load; no random start
  position of a loop was found, and the sources have no propagation delay either.
- **Standing still [O].** After the start (30 s on), the standing runs hear only the crowd
  (−25 to −34 dB), the player's idle (−27 to −32 dB) and the reverb return. No opponent voice
  has energy, and there are no hits. The bursts in the owner's standing segment are not
  reproduced; his next recording has voice rows that name their source.
- **Bands against the original [O], not matched.** Mono RMS, 0–40 s, the original's c1/c2
  (Lacetti, keyboard driving, scale 100) against the port's Donington runs (autopilot, the
  `--drive` car): full −16.7/−16.3 dB against −13.3 to −15.0; 40–150 Hz −26.9/−26.0 against
  −20.0 to −21.3; above 6 kHz −37.9/−37.7 against −41.8 to −48.0. The port sits about 2 dB
  louder, with relatively 5–6 dB more low bass and 4–10 dB less treble. The car, driving and
  camera differ, so this is a lead, not a finding. Queued: a car- and camera-matched band
  comparison.
- **Bands with the car, the field and the camera matched [O] (row 217, 2026-12-22).** The port as a
  Lacetti at Donington Park, start 12 of 12, chase camera, stereo, effects 100, speech 0, 39 s of
  autopilot racing, against the loud parts of the original's c2 (13-26.5 s), c3 (34-43 s) and c6
  (18-29 s, all +40 dB). "Tone" is the band's difference after the difference of the full level.

  | Band | Original (c2 / c3 / c6) | Port, 12-51 s | Tone |
  |---|---|---|---|
  | full | -14.6 / -14.5 / -14.8 | -13.2 | |
  | 40-150 Hz | -27.6 / -28.1 / -28.0 | -25.7 | about +1 dB |
  | 150 Hz-1 kHz | -16.0 / -15.9 / -16.1 | -13.8 | about +1 dB |
  | 1-6 kHz | -21.3 / -21.2 / -21.7 | -25.5 | -5 to -6 dB |
  | above 6 kHz | -38.5 / -38.8 / -39.0 | -40.8 | -3 to -4 dB |

  The original played its music at 100 and the port had none. The low-bass difference of 5-6 dB in
  the bullet above is mostly gone with the camera matched. `tools/audio_band_compare.py` prints the
  table. The next bullet settles the treble: it was the music.
- **The original without music [O] (row 217, 2026-12-23).** One run of the original with music 0,
  effects 100 and speech 100 (Race Day, Touring Cars, Lacetti, Donington Park GP, start 12 of 12,
  stereo), once in the chase camera and once from the bonnet, driven by a script that also logged
  speed, throttle and the gap to the nearest car ahead. The levels below are absolute, port minus
  original, with windows of equal speed and throttle.

  | Player's car on its own, full throttle | full level | bands |
  |---|---|---|
  | chase, 30-45 m/s | -0.4 dB | within 0.2 dB, 40-150 Hz -4.7 dB |
  | chase, 45-60 m/s | +0.1 dB | 40-150 Hz +2.9 dB, 2-3.5 kHz -5.1 dB |
  | bonnet, 30-45 m/s | +0.6 dB | within 0.6 dB, 40-150 Hz +2.6 dB |
  | bonnet and chase, 15-30 m/s (few windows) | about +2 dB | |

  With the field, the first 3 s after the start have both cars in the pack: the full level differs
  by 0.0 dB in the chase camera and +1.5 dB from the bonnet, 150 Hz-1 kHz by +0.6 and +2.2 dB.
  Over the first 45 s the port is 3.5 dB (chase) and 5.4 dB (bonnet) louder, nearly all of it at
  100-630 Hz, and equal within 1-2 dB above 1 kHz. **[I]** That is the distance to the field, not
  the mix: the script in the original fell back (nearest car ahead 28 m after 3 s, more than 125 m
  from 9 s on), and the port's autopilot had another car within 25 m in nearly every window.
  Not covered: the car idling on its own, and a longer drive inside the pack. Single bands at one
  speed still differ by 3-5 dB; they change sign with the speed, so they are no tone error.
- **The spatial check judged HRTF on the wrong band [O] (row 177, 2026-12-10).** A head-related
  filter gives little level difference between the ears below about 1.5 kHz, where most of the
  engine energy sits; it places those sources by time difference, which a level correlation
  does not see. On the broadband mix the opponents' L/R correlation was 0.24–0.47 for HRTF
  (stereo 0.74–0.83), and the owner's 0.46 "fail" was that. `tools/audio_spatial_check.py` now
  judges the sides (opponents' L/R, front/back, impacts) on a first-difference mix (+6 dB per
  octave), and the level step still on the broadband one. On cdd4bd35 the HRTF runs then give
  r 0.80 (chase) and 0.60 (head-cam) with side agreement 1192/1201 and 871/925; the stereo runs
  stay at 0.83 and 0.74. A window set whose opponents all sit on one side (the standing grid:
  everyone within 30 m is on the right) has no correlation to speak of; it passes on side
  agreement alone and prints "one-sided" (830/830 HRTF, 752/752 stereo). The F1092 references
  still pass (stereo chase r 0.83; 5.1 head-cam r 0.70, front/back 2410/2418). The check also
  skips the voice log's text rows, which made it stop with a parse error since F1211. The
  owner's 3227bc57 recording still fails on the new check (r 0.52, side agreement 1001/1394,
  impacts 20/27): that build had no master stage and no camera filter, and its clipping and DC
  (§49 above) disturb the balance; listen-test-2 gives the comparable recording.
- **Clicks and level steps [O] (2026-12-10).** On cdd4bd35 the click detector of
  `tools/audio_health_check.py` finds 0.6–0.9 per second over whole files. In the stereo
  head-cam run all but two of them fall in the first 0.22 s (two bursts at 0.07–0.10 s and
  0.15–0.17 s, second differences up to 0.15 at a 0.004 reference), as the race's voices start;
  the HRTF head-cam run has the same bursts, weaker, and the chase runs none. The pre-F1211 build
  85109d2a has the same bursts, so they are the player's cockpit engine onset, not the master
  stage, and they do not repeat: nothing in these recordings is choppy past the first quarter
  second. The 0.5 s level step reaches 7.7–10.7 dB (p95 2–4 dB) at hits and the start, against
  15.5 dB in the owner's recording.
- **HRTF stutter and hiss from denormal tails [O] (row 177, 2026-12-11).** In listen test 3
  (C9D07A76) the owner heard heavy stutter and hiss in HRTF mode from the first-corner pack on,
  and in the replay and post-race menus; stereo was clean. The recording itself was clean (the
  recorder runs inside the output callback), so the fault was a late callback. Exponential
  glides and one-pole filters never reach zero: once a pack has passed on every side, every one
  of a voice's 24 virtual-speaker channels held a denormal pan gain (`stereo::Stereo`,
  `g += (t - g) * 0.002`) or filter state, and each denormal operation costs about a hundred
  cycles. `audio_mix::flush` (|v| ≤ 1e-10 → 0) now ends the pan, ambience, collision-loop and
  tyre glides, the camera low-pass, the DC monitor, the bus writes, the binaural chains and
  the reverb at exact zero; an idle binaural chain sleeps again. voice_out records the audio
  thread's load (`audio_load` rows, the share of time spent producing frames) and
  `tools/audio_voice_check.py` fails at 80 %. Milan, 11 opponents, head-cam, HRTF: before,
  the load rose from 45 % on the grid to 100 % after the corner and stayed there; after, 59 %
  at most at the corner, then 33–35 %; stereo 22–28 %. Details in the row 177 log entry of
  2026-12-11.

## Ordinary replay crowd updates (G386)

The active audio-manager frame function 0x4549F0 reaches Ambience at
manager+0x24BA0 through virtual slot +0x10. Its 0x453200 update reaches
Crowd at Ambience+0x230 through the same slot. The Crowd table 0xCB2B44
maps that slot to 0x44E220. The constructors confirm both receiver
offsets. Original replay shuttle audio 0x44E860 runs under the same
active manager gate. Its 0x4430C0 trim covers groups 0 through 7.
Crowd is group 11 and follows the surrounding flow mode. Ordinary race
replay inherits the race mode, a pause-menu replay keeps Paused, and
results replay sets Normal.

The explicit crowd override runs in the Drift GP cinematic. Its entry
0x5986F0 supplies the cinematic camera position and the source
small_crowd/race_end_method options through 0x429560 and 0x427950.
Its teardown 0x598180 calls 0x4120C0 and clears the override. The
ordinary replay still uses a selected car and the camera listener.

The port updates ordinary replay crowd from the shown recorded player
after camera propagation. It reuses the source emitter bank and the
existing flow mix. Live contact-triggered gasps stay on the live
simulation path. The device-free fixture checks the active signal from
race and results, pause attenuation, and hush after exit and after
discarding future frames. Terminal replay keeps the existing behavior.
This check exercises the real decoder up to PCM.

- **The race start after row 216 (F1682, 2026-12-22) [O].** Milan route_0, stereo, chase camera, 11
  opponents, the player standing, muted output, `GRID_AUDIO_RECORD`; one run with the build before
  the AI pitch offsets and one with them. Times from the first engine sound:

  | | Before | After |
  |---|---|---|
  | Master input peak, first half second | 1.29 | 0.54 |
  | Limiter gain, first half second / at 0.5 s / at 1 s | −3.23 / −2.80 / −2.07 dB | 0 / 0 / 0 dB |
  | Windows with engines in phase (`audio_voice_check.py`, coherent) | 3 | 0 |
  | Half seconds of 46 with more than 0.1 dB of reduction | 14 | 11 |
  | Deepest gain once the rivals pass and touch the car | −3.04 dB | −2.68 dB |

  The rivals drive off at once in this launch, so a long idle on the grid is not covered, and the
  two races are not equal moment by moment after the start. Nobody has listened to the recordings.

## 50. Replay audio heard from the live camera (2026-12-12, F1378)

**Symptom.** The Instant Replay went silent for about 1.25 s at every loop (build 3ddafa83d).

**Cause [V].** Two `Update` systems place the viewer camera: `drive_present` (the live shot) and
`replay::frame_camera` (a replay's shot over it). The listeners read the root camera's `Transform`
through `Listening` (§37), but were ordered only after `drive_present`, so a replay could be heard
from the live camera, where the live car had stopped. With a replayed car past the 175 m engine cut
the engine was silent until the car came within range; measured on milan route_0 the mix stayed
under -70 dBFS for ~1.55 s after each loop.

**Fix.** Sets `PlaceView` and `Hear` in `engine_sound`; `order_hearing` configures
`Hear.after(PlaceView)` and every sound plugin with a listener system puts it in `Hear`. A new
listener must join `Hear`; a new system that moves the viewer camera in `Update` must join
`PlaceView`.

**Evidence.** Before: 10 silent stretches in 10 loops. After: none in 137 s, the player engine
voice present throughout (`local/probe/fix1`).

**The replay's audio camera (row 211).** 4139F0 [O] sets the group-mix camera (+0xC1C) once a
frame from 0x421AA0 while the in-race flag (+0x34D5F) is set: EndOfRace (+0xBF0 == 6) gives
DetachedMultiCar, otherwise the view's class does (0 Chase, 1 Bonnet, 2 DetachedMultiCar,
3 Internal). A trackside view (class 2) is heard from car + 0.25·d (§22); that a replay's
director shot reaches it as that view is an interpretation [I]. Port: the replay session keeps
the audio camera of the frame it shows (`Session::audio_camera`): a director shot is
DetachedMultiCar, a car view takes its rig's class through `camera::rig_audio_camera`, the same
function the live view uses. `Listening::camera()` prefers it and applies
`audio_mix::Camera::in_mode`, so EndOfRace is DetachedMultiCar for every caller. Before this a
replay watched from head-cam was mixed as Internal, and a trackside shot more than 175 m from
the player car cut its engine (one shot on the fixture, 181 m).

## 51. Drift GP results scene sounds (2026-12-12, row 54)

Traced statically while the build pause held; nothing of this is ported yet (docs/DISCIPLINES.md
§7, "Results scene").

**Counter ticks [D 0x5A1BD0, 0x49E2F0, 0x49E510, 0x4A0F50].** The results scene (StateRaceIntroDrift
enter 0x5A1BD0) gives each score counter a loop sound (counter +0x120) and a finish sound
(+0x140), set through 0x4838F0 and 0x4B3990:

| Counter | Loop | Finish |
|---|---|---|
| player, left panel (+0x50) | `raceout_drift_tick_loop_r` | `raceout_drift_tick_finish` |
| rival, right panel (+0x54) | `raceout_drift_tick_loop_l` | `raceout_drift_tick_finish`, empty when +0x17B |

- Tick 0x49E2F0: in loop mode (+0x17D) the loop starts once, through `race_effect(loop, 1, 1, 0)`,
  when the value first changes (+0x17C marks it started). The other mode retriggers the sound
  every +0x184 frames instead; the results scene uses loop mode.
- Finish 0x49E510: when the last queued command ends and the loop has started, it stops the loop
  with 0x429570(loop, 0) and plays the finish once (`race_effect(finish, 0, 1, 0)`), then sets
  +0x16C.
- Continue: 0x59D220 calls 0x4A0F50 on both counters, which jumps each to its target and runs the
  finish, so a press stops both loops and plays both finish ticks together.

**Stop by name [D 0x429570, 0x4282B0].** 0x429570 picks the bare name when the manager is in the
front end ([mgr+0x29064] != 0) and `low_<name>` otherwise, retrying with the other form if the
effect is missing. 0x4282B0 walks the 20 polyphonic HUD slots, takes the first one whose effect
name matches, and stops its voice at once (fade 0, mech_audio_stop 0xA23350) or fades it; it
returns whether a slot was found. The two monophonic slots are not searched. The port's
`hud_audio::Player::stop` does the same (F1415, row 275). `Player::stop_looped` ends every
looped voice in any slot; the race HUD sends it once when the race stops (`Listening::stopped`)
or a replay starts, as the other looping race voices do (§29).

**Stop flag [D static, F1416].** The HUD play call 0x43E770(buf, flag, restart) stores
`flag` in the slot's byte +0x770. `race_effect` (0x440E10, stdcall `(name, flag, restart, f)`)
passes its second argument through, and `play_ui_sample` (0x470A60) passes its third.
- Reader: 0x4200C0 (thiscall on the HUD manager) walks the 20 polyphonic slots and stops every
  voice whose +0x770 byte is set, at once (mech_audio_stop 0xA23350). Nothing else reads +0x770.
- 0x4200C0 runs from two places, both of which also set the audio manager's in-race flags
  (+0x2484D, +0x34D5F, +0x2951E, +0x29468, +0x26370 = 1, +0x1A6FC = 0) and call 0x4112E0:
  0x420280 (thunk 0x470EA0), called when the race intro hands over to the in-game cameras
  (0x58BAF0) and when the drift cinematic camera is torn down (0x598180); and the message
  handler 0x424B90, which the audio message collector 0x44C670 subscribes through 0x6D7070 to
  `BeginStartLightSequence` (name getter 0x468E90 → 0xCB1110).
- Flag 1 is passed by the race-intro camera samples (0x5977B0 at 0x59797A, 0x597AAC, 0x597C10;
  `race_intro_start_look` 0x597EB3, `raceintro_cam_move_slow`), the intro cue handler
  (0x59C01A in 0x59BE60) and the results counter loop (`fe_counter_tick` 0x49E4EE passes the
  counter's loop byte +0x17D); 0x486E85 passes a data-driven byte (+0x71 of its object). Of 110
  `play_ui_sample` calls 70 pass 0 and 30 were not resolved; every menu, light, drift, overlay
  and whoosh effect the port plays passes 0.
- [I] The flag means "this sound belongs to the race intro": the intro's sweeps and cues are cut
  when the cameras hand over or the start lights begin, however far they have played.
- Which intro sample plays when [D static, F1442; FRONT_END_FLOW.md "Race-intro shot rules"]:
  the shot walker 0x5977B0 plays `raceintro_cam_move_1shot` for a one-slot step (side toggle)
  and, on every dolly restart (a step of three or more slots), stops the slow and fast loops,
  plays `raceintro_cam_move_fast`, sends `race_intro` and plays `raceintro_cam_move_1shot`; a
  two-slot step (direct look) plays nothing. Each `trigger_distance` cue plays
  `raceintro_cam_move_slow` (0x597E30). All of these pass flag 1. The `left_right_slow`,
  `right_left_slow`, `left_feint` and `right_feint` names the walker sends for three- and
  four-slot steps go to the camera, [I] as animation events, not samples.
  The nomination `race_intro_choose_speech_queue` always sets the queue length to 1 (0x6AEB66) and
  the walker acts only for 0 < i < length, so its shot steps, and their 1shot and fast plays for
  later cars, never run in the released game.
- Port: `hud_audio::Player` keeps the flag; the race intro does not send its samples yet (§55).

**Data [V: FEMappings, CMSamples bank `audiohud`, 40 kHz].**

| Effect (in race) | Variety | Length | Flags |
|---|---|---|---|
| `low_raceout_drift_tick_loop_l` | `out_lp_tick_l` | 0.0696 s | 0x30 (looped, stereo) |
| `low_raceout_drift_tick_loop_r` | `out_lp_tick_r` | 0.0696 s | 0x30 (looped, stereo) |
| `low_raceout_drift_tick_finish` | `out_tick_finish` | 1.135 s | |
| `low_raceout_winlose_prewhoosh` | `out_winlose_pre` (−7 dB) | 0.905 s | |
| `low_raceout_winlose_whack` | `out_winlose_wha` | 2.791 s | |

The tick loops loop through the sample's 0x10 flag; the second argument of HUD play (0x43E770)
is the stop-on-state-change flag, not looping.

**Win/lose stingers [V: fePersistentDatabase.pssg].** No code plays them. They are `sample`
attributes on keys of the `show_winner_loser` animation events (pssg offsets 0x64615, 0x64FAB,
0x67A85, 0x67D2C), so they sound when 0x599A30 plays that animation on both panels. The port
plays no front-end animation `sample` key anywhere; that is a general gap of the OSD animation
player, not of this scene.

**Ambience [V].** With +0x179 clear, enter asks for `driftResultsAmbience` through 0x47B0A0 →
0x445220, an external speech request. The name has no entry in `audioEventSpeech.bin`, so the
shipped game plays nothing for it; the port needs nothing.

## 52. Swooshes: the listener ray probes and the ready byte that is never set (2026-12-13, row 207)

Static analysis of the hash-pinned image; nothing was heard or captured. It replaces the guess of
§7.4 that the swoosh triggers read "distances from the listener to nearby geometry" with the
actual mechanism, and finds that the whole system is switched off in the shipped build.

**Where it runs [O].** audio_manager_frame 0x4549F0 builds the probe rays through 0x421530
(0x454AD2) and calls the update 0x44E860 with the listener matrix (manager +0x34C60) only while
manager byte +0x34D5E is set. The audio job 0x467E20 sets that byte for load mode 2, the race
mode (§30) [I: strong]; 0x440EE0 (reached from 0x470C20), 0x43F2B0, 0x445DF0, 0x467120, 0x467A10
and the speech constructor 0x466BA0 clear it. The swoosh object sits at manager +0x1AB30; its
vtable at .rdata 0xCB1FD0 holds the load 0x441F40 (+0x1C) and the unload 0x421300 (+0x20).

**Five ray probes [O].** The constructor-like init 0x42AEA0 stores five directions in the
listener frame and a length for each:

| Probe | Direction (x, y, z) | Length |
|---|---|---|
| 0 | (1, 0.0125, 1.72) | 10 m |
| 1 | (−1, 0.0125, 1.72) | 10 m |
| 2 | (1, 0.15, 0.1) | 10 m |
| 3 | (−1, 0.15, 0.1) | 10 m |
| 4 | (0, 1, 2) | 25 m |

0x421530 turns each into a segment from 1.25·dir to length·dir, transformed by the listener
matrix (+0x310..+0x340) and position (+0x2E0), flags 0x11, and submits the five through the query
object at +0xC and 0xA72570. 0x421380 reads them back through the static-track raycast 0x96B7F0
(GROUND_QUERIES) and keeps the nearest hit: d = length·fraction, the change since the last frame
at +0x234[i] = old − d, the distance at +0x1B0[i], the hit point at +0x260 + 16·i and a smoothed
distance at +0x2C4[i] (probes 2 and 3 halve toward the old value). Whether the query object also
returns cars was not traced [I: unknown].

**The update 0x44E860 [O].**
- The listener position comes from the matrix translation; the per-frame displacement
  |pos − old pos| (not yet divided by dt) drives the level +0x2D8: a lerp of the preset's −12..−2 dB
  by the linstep of the displacement between `Swoosh_Info` 1.2 and 1.75, and below 1.2 an extra
  −(1 − d/1.2)·48 dB. The level therefore depends on the frame rate [I: 36–52.5 m/s at 30 Hz].
- Gate: ready byte +0x371 ≠ 0, the preset +0x36C ≠ 0 and [[+0xC]+0x24] == 0; otherwise the rest
  is skipped (0x44E88F → 0x44ECBD).
- Then speed = displacement/dt; above 10 m/s 0x44B1D0(4, dt) runs for probe 4 only. 0x44B1D0
  ignores changes over 25 m; a fall of the distance by more than 10 m (debug text "%i moved IN by")
  calls 0x4427A0, which plays `ShwooshOver` (+0x360) at that level on group 5 (World Coll) when the
  level is at least −42 dB. A rise by more than 10 m only marks +0x248[i]. Probes 0–3 are 10 m long,
  so their change can never exceed 10 m: only an overhead or forward obstruction (a bridge,
  gantry or tunnel mouth appearing within 15 m of a 25 m ray) could trigger a swoosh.
- The players of the other varieties are dead: 0x442270 (`ShwooshSmall`) and 0x442500
  (`ShwooshMedIn`/`MedOut`) are called only from 0x44B2F0, which has no caller; 0x4428D0
  (`ShwooshTunIn`) and 0x442A00 (`ShwooshTunOut`) have no caller at all.

**The ready byte is never set [O; I for indirect writes].** A scan of every disp32 operand 0x371
in the image finds four uses: the reads in 0x44E860 and 0x418A60, and two writes, both of zero
(the init 0x42AEA0 and the unload 0x421300). The load 0x441F40 passes +0x370 to the bank helper
0x422290, which writes only that byte (load requested) and returns whether the bank
`env_swooshzing` is loaded; on success 0x441F40 resolves the six varieties and the preset and
returns 1 without touching +0x371. Other users of the same helper set their own ready flag after
loading (0x4412A0 sets +0x27E, the HUD 0x43E650 sets +0x890, 0x461650 sets +0xA44, 0x44A9D0 sets
+0x27F); the swoosh load has no such store. No other code takes the address +0x371. So the
update returns at the gate on every frame and the shipped game never plays a swoosh, like the wind
loops of §7.4. The port's silence matches the original; row 207 is closed. A live read of the
byte during a race would turn [I] into [V] (CAPTURE_BACKLOG row 42).

## 53. Track prop sounds: audioProps, the three triggers and the debris pass (2026-12-14, row 208)

Static analysis of the hash-pinned image and the shipped `audioProps.bin`, `CollisionInfos.bin`
and `ImpactVarieties.bin` (decoded with `grid-binxml`); nothing was heard or captured. Markers as
elsewhere: [D] read from the code or data, [I] interpretation. Row 208 is narrowed to the port
rows 384, 385 and 387.

### 53.1 The data [D]

- `audioProps.bin` has two parts. First 59 presets, each a name and four CollisionInfo names:
  `impactCollisionInfo` (the hit), `childImpactCollisionInfo` (a loose piece hitting things),
  `breakCollisionInfo` (the prop breaks) and `uprootCollisionInfo` (the prop is torn from its
  mount). The naming is consistent: `imp_*` for hits, `obj_*` for loose pieces (`obj_con`,
  `obj_tyre`, `obj_branchbig`, `obj_plankmed`, ...), `brk_*` for breaks and
  `uprootSmall`/`uprootMed`/`uprootLarge`; the car-part presets `car_*` use `part_*` infos. A
  tree, for example, is `imp_treetrunk` / `obj_branchbig` / `brk_branch` / `uprootLarge`.
- Then one block per track with one `Prop` per prop model: the model file name (the same names as
  the port's prop templates, for example `tyre_stack_single_red`, `armco`), a preset name and an
  optional `impactVariety`. There are 814 `Prop` rows for 739 distinct file names. The most used
  presets are `Dummy` (132), `wallcon` (119), `armcoMed` (54), `fencemesh` (42), `tyrewall` (40),
  `wallMetal` (40), `metal_crate` (35), `roadlamp` (25) and `brake_marker` (21).
- Three file names appear on more than one track with different presets
  (`vending_machines_a`, `railings_b`, `concrete_fence_white_end`). The loader ignores the track
  blocks (below), so the first row in file order decides for every track.
- The CollisionInfos follow the car curve of §7.3 (collision_audio_at 0x435EA0): `imp_roadcone`
  and most hits use preset `prop2` (1.79 to 17 m/s, −10 to +2 dB, pitch 0.9 to 1.1), breaks and
  branches `prop3` (the same numbers), loose tyres `prop5` (3.0 to 5.175 m/s, −7 to +1 dB), and the
  uproot infos use preset `prop`, whose maxVel (1.0) is below its minVel (1.79). The car-part bands
  `partSoftCol`/`partMedCol`/`partHardCol` cover 0.5–8.9, 8.9–22.35 and 22.35–35 m/s.
- The presets use 84 distinct CollisionInfos, all present in `CollisionInfos.bin`. Their varieties
  belong to `env_trackprops` (75), `car_collisions` (7, the `part_*` infos), `audiohud` (1) and
  `env_swooshzing` (1, the silent `Dummy`) [D, from the decoded files]. Loading `env_trackprops`
  beside `car_collisions` therefore covers every prop sound.

### 53.2 Loading and lookup [D]

- The element callback 0x45E220 (registered by the track-object loader 0x464C40 with the audio
  manager as `this`) reads the file. Each preset becomes a 0x38-byte object (0x421010): its name
  and the four CollisionInfo pointers, resolved by name through 0x42D3B0, a case-insensitive
  search of the manager's CollisionInfo list. Presets are kept in a vector at manager +0x4F50.
- It then counts every `Prop` of every track block, reserves that many 0x30-byte records in a
  vector at manager +0x4F60, and appends one record per row: the file name, the preset pointer
  (NULL when the name is unknown, so indices stay aligned) and the `impactVariety` pointer or 0.
  There is no track filter: all tracks' rows are loaded for every race.
- Props: 0x431450 → 0x42D4F0 walks the world's template list (world +0xBBF4), drops the last four
  characters of each template's file name (`.max`, 0xA675A0) and stores the record that 0x42D450
  finds, ignoring case, at the template node +0x54. No name in the table has an extension, and the
  first match wins. The file name first goes through a 32-byte buffer (0xA66940 with size 0x20), so
  only its first 31 characters count and at most 27 are looked up. The table is written for that:
  73 rows are cut at 27 characters (`armco_square_grey_main_sect` for
  `armco_square_grey_main_section.max`, `gg_brake_marker_01_i_right_`), and the five longer rows
  can match no prop. A lookup of the whole name misses all long-named props.
- Materials: 0x4362A0 returns the index of the first record of a name, or −1. Its only caller
  0x4440A0 does this for every physical material record (manager +0x3C) by the material's `AUDIO`
  name and keeps the index as an i16 at record +0x2A. The table's eight `CAR_*` rows are the
  `AUDIO` names of `car_materials.xml` (`BONN` → `CAR_BONNET`, `TYRE` → `CAR_TYRE`, …), so a car
  part finds its row through the material of its box (§53.5), not through a file name. The plain
  `CAR_` of the car's own hull has no row.

### 53.3 Hit [D]

- The car contact listener 0x4563F0 (§7.3) passes every solved contact with a world body to
  0x448600 with the car's intensity `x = 10·impact/mass` (the same `x` as the car's own
  collision sound; with the drift sentinel, `x = 10·|v|`). 0x448600 looks at the touched
  primitive's user data:
  - an intact prop (the entity's own body): its template's record, always;
  - a piece of a broken prop: only when the piece is fixed (byte +0x16 of the piece data), or with
    the drift sentinel. A loose piece therefore makes no hit sound in an ordinary contact; its
    knock is the impulse of the per-frame pass (§53.5);
  - a detached car part has neither and plays nothing here.
- 0x43BE90 then plays the preset's `impactCollisionInfo` at the contact point when
  `minVel ≤ x`: one one-shot through collision_audio_at, priority 1, mix group 5 (World Coll),
  with the same curve as the car sounds. One car contact can therefore make both the car's sound
  (§7.3) and the prop's hit sound.
- 0x43BE90 passes the flags (1, 0, 1). 0x435EA0 checks the per-variety cooldown
  ((rand % 3 + 1) · 0.1 s) only when the first and the third flag are both set, so hits have the
  cooldown.

### 53.4 Break and uproot [D]

- The Audio Collisions Queue (built by 0x449190, which the audio-manager constructor 0x466BA0
  calls) subscribes to two engine messages.
- Break (`NeBehaviourBroadcastMessage`, handler 0x43DDD0): the preset's `breakCollisionInfo`
  at `x` = the length of the velocity carried in the message, at the message's position. The
  sender is `break_entity` 0x7D5180 (message vtable 0xCB1444): the position is the entity's world
  translation, and the velocity is the recorded (v·n)n of the body that broke it, before the
  explosion factor. A break passed on over a link carries a zero vector and stays below the
  minVel gate. The flags are (0, 0, 1): no cooldown.
- Uproot (`NeConstraintBreakMessage`, handler 0x43DF60): the preset's `uprootCollisionInfo` at
  a fixed `x = 1.0`, at the body's position, priority 1, group 5, flags (0, 0, 0), so no
  cooldown (message vtable 0xCB1470, sent from 0x7C465C). collision_audio_at itself
  returns without a sound when `x` is below the info's minVel, and every uproot info uses preset
  `prop` (minVel 1.79), so with the shipped data an uproot is silent [D]. The port should keep
  the path (data-driven) and will be silent for the same reason.

### 53.5 Loose pieces and car parts: the per-frame pass [D]

- The queue's per-frame update 0x454620 (slot 4 of vtable 0xCB2B18, once per audio-manager frame)
  calls 0x44E100 while the queue is active. 0x44E100 walks every body of the physics world and
  looks for a record:
  - a body with user data is a piece of a prop: the record of its template, and always its
    preset's `childImpactCollisionInfo` (0x43DFC0);
  - a body without user data (a detached car part, a lost wheel, a car): the material of its first
    primitive (0xA69350, 0xA6A240) and that material's record (+0x2A, §53.2). With an
    `impactVariety` 0x4493A0 picks one of its three infos, otherwise 0x43DFC0 plays the preset's
    `childImpactCollisionInfo`. No record, no sound: the mirrors and calipers, whose box has the
    plain material `CAR_`, and the cars themselves.
- Both play only when the body collected an impulse in the last physics step (body +0x40C). Their
  `x` is the impulse length (+0x240) divided by the body's mass, a velocity change in m/s, at the
  body's position, priority 1, group 5, flags (1, 0, 1), so with the cooldown. 0x43DFC0 plays when
  `minVel ≤ x`.
- 0x4493A0 picks soft when `x` is in its [minVel, maxVel], else med when it is in that range, else
  hard; nothing plays below soft's minVel. With the `part*Col` bands this is the
  soft/medium/hard choice for car parts. `CAR_TYRE` has no `impactVariety`: a lost wheel plays the
  child info of preset `car_tyre`.
- The part's material is 9D9F80's choice by part id (docs/VISUAL_DAMAGE_PARTS_RESEARCH.md): bonnet,
  boot, bumpers, doors, exhausts, spoilers and wings have their own, everything else `CAR_`.

### 53.6 Rolling loop: present but unreachable [D/I]

0x454D60 holds the logic for a rolling/scraping loop on up to five moving bodies (start a looped
voice when an impulsed body moves faster than 0.5 m/s, raise its level while it keeps rolling,
group 5). No call, jump, vtable entry or stored address in the image reaches it (an exhaustive
scan of direct calls and jumps plus a search for its address as data) [D]. Its owner (built by
0x421080, vtable slot 4 = 0x454CC0) only fades and stops voices that nothing starts, so [I] the
shipped game never plays a prop rolling sound and the port should not add one.

### 53.7 What the port needs

- Row 384: ported in F1656. `prop_audio::Table` holds the rows (first name wins, the 27-character
  lookup of §53.2) and `prop_audio::step` plays hits, breaks and uproots on World Coll through
  `collision_audio`. The hits come from the solved car contacts (`PropWorld::hits`), the drift
  sentinel from the swept posts, the break speed from the body that broke the prop
  (`BreakEvent::speed`). `Bank::load` adds the `env_trackprops` samples that the varieties name.
- Row 385: ported in F1674. `prop_audio::landings` runs after each physics step over the loose
  pieces and the parts and wheels that cars lost, with `x` = impulse/mass, the material rows of
  §53.5 and the `impactVariety` band choice.
- Row 387: `Curve::at` is wrong for a CollisionInfo whose maxVel is below its minVel. The
  original's curve treats that case as fully on (t = 1) once `x` passes the gate; the port's
  `clamp((x − min)/(max − min))` gives t = 0. The `temp` preset (3.0 > 1.0) is used by 101 infos,
  among them the car's `carBot*`, `Yaw*` and `Pitch*` one-shots that the port already plays, so
  those play 3 dB quieter and at pitch 0.9 instead of 1.1 today [D for the formula; not heard].
  Fixed in F1454: `Curve::at` now orders the two speeds the way 435EA0 does (t = 0 up to the
  smaller, 1 from the larger, the lerp between), so past the minVel gate an inverted info plays at
  its max values. Correction from the decoded file: the 101 `temp` users are not inverted where
  it matters, because each car info (`carBot*`, `Yaw*`, `Pitch*`) sets its own minVel and maxVel
  (carBotSoft 0.175 to 0.37). Only 5 infos come out inverted: the `prop` users `uprootSmall`,
  `uprootMed`, `uprootLarge` and `FIXME` (1.79 > 1.0), and the scrape info `DirtScrub`
  (0.1 > 0.02), whose level the scrape loop takes from its envelope, not from `Curve::at`. So the
  car one-shots never played too quiet; the fix matters for the uprootings of row 384 [D]. The
  same commit adds 435EA0's first test to the port's one-shots: below the info's minVel it returns
  before 435B20, with no sound. The band choices of 0x4493A0, 0x4535A0 and 0x4486E0 test minVel ≤ x ≤ maxVel
  literally, as the port's `Curve::contains` does, so an inverted soft or med info never takes
  `x` in either [D].
- The spatial-audio work on the sfx path (row 214) is not touched here; these rows describe the
  rules only.

## 54. Engine load: the lift-off crossfade, the downshift blip and the displayed RPM (2026-12-22, row 210)

Static reading of the unpacked executable; the original was not recorded. All functions run inside
0x451770, once per frame, after 0x414970 (the rev limiter). [D] unless marked.

**0x451580, the RPM blend.** +0xC8, which sets the pitch, is copied from +0x48 before this point, so
the blend never changes the pitch. While a shift is younger than fGearUpShiftTime (up) or
fGearDownShiftTime (down), +0x48 = (1 − q) · (+0x58) + q · (+0x48), with q = (t/T)² for an upshift
and t/T for a downshift. Otherwise +0x58 = +0x48.

**0x422CA0, the load.** In order:
- *Downshift blip.* For fGearDownEffectTime after a downshift the throttle level +0xB0 is at least
  fGearDownMinThrottle: 0.25 for 0.309 s in all 45 shipped engine inis. Two factors +0xA4 and +0xA8
  would fade it in and out. They have no ini key, and no writer was found in the constructor
  0x4223D0 or among the absolute offsets of the loader 0x423BB0 [I: zero, so no fade].
- *Load target.* 1 above an applied throttle of 0.12, else the throttle. In neutral
  −(+0x3C + 0.04) · 12.5. While the limiter cuts, 0. If the target is below 0.1 or the limiter cuts,
  and the displayed RPM rises (+0x3C < 0), the target is −100 · (+0x3C), limited to ±1.
- *Crossfade +0xCC.* Moves half of the way to a higher target and a quarter to a lower one, each
  frame. 0x42DE60 turns it into the phase between the on-load and off-load recordings.
- *Overrun lift +0x330.* While +0xCC > 0.01 it sinks by 0.15 a frame to −6; otherwise it rises by
  0.01 a frame to 0. 0x42DE60 subtracts it from the off-load level, so after a pull of 40 frames the
  off-load recording starts 6 dB louder and settles over 600 frames.

**0x414C70, the end part.** Below 0.6 the RPM +0x48 may fall only at a limited rate while vehicle
+0x1971 is set [I: treated as set]. Then +0x20 = +0x48, +0x4C is that RPM on the physical scale (the
idle remap of 0x422A40 undone) and +0x3C is its fall since the last frame. +0x44, computed from the
upshift mix, has no reader.

**Port.** `engine_audio_shift::Shift::{blend, blip}`, `engine_audio_load::{load, displayed}`, called
from the continuous mixer for every car. Before this the crossfade jumped to the applied throttle at
once, the overrun lift was missing and a downshift had no blip. The rates are per 16 ms block, as for
the rest of the controller (the original runs them per rendered frame).

**Measured** (2026-12-22, `grid-engine-continuous`, one scripted Lacetti drive, engine voice alone,
the same physics trace both times; RMS level with the port minus the level without it):

| Moment | First 0.2 s | 0.3-0.6 s | 0.6-1.3 s |
| --- | --- | --- | --- |
| Idle after the engine sound starts | +5.6 dB | +4.7 dB | +4 dB, then 0.01 dB less per frame |
| Pull from idle | -0.1 to 0.0 dB | 0.0 dB | -0.1 dB |
| Upshifts 1-2 to 3-4 | +2.1 to +2.8 dB | -0.2 to +0.2 dB | 0.0 dB |
| Lift at the end of the pull | +6.6 to +7.3 dB | +5.9 dB | +5.6 dB |
| Downshifts 5-4 to 2-1 while braking | +2.8 to +8.6 dB | +5.1 to +6.9 dB | +4.9 to +5.9 dB |

Against full throttle just before the lift, the same renders give (RMS, engine voice alone):

| After the lift | Without the port | With it |
| --- | --- | --- |
| 0.02-0.24 s | -10.6 dB | -3.7 dB |
| 1.2-1.5 s | -11.9 dB | -6.3 dB |

So the engine gets quieter on a lift, but by about half as many decibels as before.

The louder idle comes from the first frames: the constructor (0x4223D0 with 0x422470) starts the
displayed RPM +0x4C and the lift +0x330 at 0, the RPM jumps to idle, and the jump counts as load. The
port starts from the same zeros, also after a restart or a Flashback [I: the original builds the
controller anew there]. The lift is gone after about 7 s of idling.

The downshift figures contain the overrun lift that is still fading from the end of the pull. No
clipped samples or failed blocks. Nobody has listened to it.

**Stall, starter and misfire [D static].** Ported on 2026-12-22 (rows 210, 219).
- 0x436640 runs on the engine controller (car audio +0x8F10, called at 0x4586CF through 0x451770). When
  the engine speed (+0x1894) falls below the running minimum (+0x17A8) it plays `stall` once and sets
  the latch +0xD8. While the latch is set and the starter turns (+0x1860), `start` loops. Both come
  from the car's own mechanical bank, at 0 dB and pitch 1. The latch also silences the damaged-engine
  loop of §17.
- 0x44D840: while the starter turns, the turbo's inputs are 0. A damaged turbo (component 1, vehicle
  +0xCDF4) drops its boost demand in `rand % 1000 < 100 · damage²` of the frames.
- Port: `engine_audio_continuous::Mixer`. The loops of a stopped engine now fade out over 10 ms while
  the car's other sounds go on; before, a stopped engine muted the whole car voice. The latch starts
  set, so a car placed with its engine at rest does not stall [I]. The original mutes `start` in a car
  rotating at 5 rad/s or more; the port does not.
- When it can be heard: the simulation holds an idling engine above its minimum, so a stall needs a
  hard stop or spin in gear, or a car that is out. Collisions do no turbo damage with the shipped
  `standard.hdm` (`damageScale` 0, MECHANICAL_DAMAGE.md), so the misfire is probably never heard.
- A replay records both for every car (`replay::frame::Effects::starter`, `turbo_damage` in 63rds, the
  step the mixer reads), in spare bits of the flag word (row 572, F1741).

**The exhaust flame +0x21DC is not a sound.** 0x451260 and 0x414970 write an event there when a
backfire starts or the limiter cuts, and another at its end. The assets name exhaust emitters
(`V_Exhaust` in `effects/vehiclepfxconfig.xml`). The reader and the port are in §58.

## 55. Race intro, loading screen, garage and results sounds (2026-12-22, row 214)

Static reading of the unpacked executable and the shipped front-end files; the original was not
recorded. 0x470A60 plays a named sample (flag: §51), 0x470AC0 stops one by name with a fade in
seconds.

**Race intro [D static].**
- setup_race_intro 0x59DC10 plays `raceintro_intro_whack` at its end (0x59E0D7).
- The reveal's end cue (0x59BE60) stops the slow sweep with the fade and the fast one at once, plays
  `raceintro_cam_move_fast` and restarts `raceintro_cam_move_1shot`. The look trigger (0x597E30) stops
  the fast sweep with the fade and restarts `raceintro_cam_move_slow`. The hand-over (0x58BAF0) stops
  both with the fade, then every flagged voice (0x470EA0). The fade is `audio_woosh_fade_time`
  (0.1 s), which exists only on `StateRaceIntro`.
- All of them pass the flag, so the hand-over and `BeginStartLightSequence` cut them.
- The scripted Drift GP and Touge openings get only `raceintro_cam_move_1shot`, 2.4 s in, from the
  opening animation's `sfx` key; it is played without the flag [I: data path 0x486E85].

**Results [D static].** 0x507B70, the enter function of the post-race results screens, plays
`raceoutro_leaderboard_app` unless the screen is entered instantly. Leaving (0x507BA0) is silent.
A leave sound, `raceoutro_leaderboard_dis`, exists on two kinds of screen the port does not have:
- the online results (`ScreenNetRaceResults` vtable 0xCCE700, `ScreenNetEventResults` 0xCCE798; enter
  0x506310, leave 0x506340);
- the pause menu's Race Positions table, to which no pause menu has a button (unused; `ScreenPauseRacePositions` vtable 0xCCF018; enter 0x507790,
  leave 0x5077C0, both unconditional).

**Animation `sfx` keys.** An event of a front-end animation names a sample and a time. The survey of
the shipped files, by panel:

| Panel | Samples | Port |
| --- | --- | --- |
| `loading_stats` | `loading_text_in`, `loading_text_out` | played |
| `drift_intro_reveal` and its track variants | `raceintro_cam_move_1shot` | played |
| `garage_01`-`03`, every zone move | `left_current_screen`, `arrived_at_screen` | played |
| `prerace_info_*` `show_winner_loser` | the two stingers | played (F1423) |
| `dd_intro_reveal` | `raceintro_cam_move_1shot` | played |
| `bank_account_list_items` | `postrace_bank_whooshes` per row | played |
| `sponsor_objective`, `do_update_info` | `postrace_driveroffer_whack` with `postrace_bank_whooshes` | played |
| `race_licence` `enter` | `postrace_bank_whooshes` | played |
| `race_licence`, a new licence | the four `new_license_*` samples | played |
| the podium's licence scene (GARAGE_WORLD.md "The podium") | `podium_climax`, `podium_rumble`, `fe_select`, `podium_open` | played |
| `car_select` car change; `driver_offers`, event details tabs; `career_podium` | `car_select_left`/`_right`; `tab_slide_down`/`_up`; `podium_lower`/`_raise` | played |
| `driver_offers` panes; `car_select` `exitback` | `minitab_up`/`_down`; `carselect_zoom_out` | played ([F2100](../log/F2100.md)) |
| `c_event_details` panes | `minitab_up`/`_down` | the port's details have one pane, row 615 |
| `options_commentary`, `options_controls_pad`/`_wheel`/`_custom` | `largetab_up`/`_down` | the port's pages have no tabs, row 615 |
| `car_region_select` enter, exit | `carselect_appear`/`_disappear` | no such page, row 615 |
| `comp_tree_name` `arrow_sfx` | `drift_rating_x3`, 0.4 s later `raceout_arrow_hit` | no such page, row 615 |
| the lobby's `playerdetails`, `player`; `multi_region_votebox` | `net_playerdetails_flip_up`/`_dow`; `podium_hover_movement`, `podium_raise` | the port's lobby has its own look |
| `list_items`, `new_sponsors` | fly-ins, sponsor offers | no code names these events [I: never played] |
| `Osd` `drift_countdown_1` | eight ticks of the combo dial | the dial is not shown |

`arrived_at_screen` is mapped to a dummy sample at -48.4 dB, so nobody hears it. The OSD
`countdown_timer` and its "go" box belong to the online 30 s timer (§28). A single-player start uses
the start lights, whose sounds the port already plays.

**Port.** `hud_sound::Message::Sample` drives `hud_audio::Player`: the garage sends it from the zone
move. The results screen plays its cue when it opens. The loading screen is a separate short app and
opens its own sink. `race_start::Presentation::sounds` sends the race intro's samples with the stop
flag and the fade; the look sound follows `Playback::looking`, the trigger distance.
`career_screen::panel_sound` plays the career's panels and the counters below. Nobody has listened to
any of it.

**Counters of the screens after an event [D static, data].** `states.bin` gives each screen a looped
tick and a last sound (`SFX_tick`, `SFX_complete`, read by 0x48CFA0). The tick starts when the number
first changes (0x49E2F0). At the end 0x49E510 stops it by name and plays the last sound.

| Screen | Samples | Moments, seconds from the screen's start |
| --- | --- | --- |
| Sponsors (0x53EB80) | `postrace_driveroffer_ticks`, `_finish` | row n: whack at 0.573 + 0.6 n, count from 0.6 (n + 1) at 50,000 a second |
| Driver offer (0x529A20) | the same | whacks at 0.873 and 1.973, the total from 2.9 to 4.4 |
| Reputation (0x537740) | `postrace_rep_ticker_ticks`, `_finish` | whoosh at 0.677; count from 1.1 (0.5 s of pause, 0.6 s for the line) for 2.5 s below 1,000 points, 3.5 s below 10,000, else 4.5 s (0x520710) |
| Bank (0x538F80) | `postrace_bank_ticker_ticks`, `_finish` | row n: whoosh at 0.322 + 0.4 n, count from 0.4 (n + 1), 1.5 s after the last amount |

The port shows these screens as text without the animation, so it counts the moments from the first
frame the page takes input [I]. Leaving a page during a count stops its loop [I].

The reputation page is the exception: `career_reputation` draws the original's panel and plays the
sounds with it (FRONT_END_FLOW.md "The reputation page after an event"). Towards a licence the loop
changes to `postrace_slowmo_tick` when the count slows down (0x508A00 [I: the moment]). When the bar
bursts, `new_license_notification` comes with the licence's name, `postrace_slowmo_bullet` 0.2 s and
`postrace_sponsor_offer_whoosh` 0.25 s later, in the player's time [D 0x5378BC, states.bin].
`new_license_cam_move`, `new_license_insert` and `new_license_disappear` belong to the part after Select
(FRONT_END_FLOW.md "Race Licence, the second part").

**Open.** The race intro's samples (backlog row 214): they join the intro camera after its rework in
rows 380-381. The panels marked row 615, the side-toggle and dolly-restart shots of 0x5977B0 (row 224), and
the lists' sounds below, where the port has no such list.

**Lists that scroll [D static].** A step up 0x4749B0 or down 0x4749D0 moves the list by a row and calls the
widget's +0x48; at either end it calls +0x4C, which plays `dead_end` (0x474950). +0x48 is `v_scroll`
(0x474920) in fourteen widgets. `IBLeaderboardList` and `IBTeamLeaderboardList` (0x5003C0) and the results' list
(0x507CB0) play `leaderboard_ud_hover` instead. The port's rankings do so too ([F2100](../log/F2100.md)); its
results have no list cursor.

## 56. Garage ambience (2026-12-22, row 218)

Static reading of the unpacked executable and of the shipped banks; the original was not recorded.

**When [D static].** Entering the garage (0x58EB60) calls 0x470C00 with 1, leaving it (0x59FAB0) with 0.
That sets the audio manager's +0xA45 through 0x434390. Clearing it stops every voice at once
(0x4200F0). While it is set, 0x44E6C0 runs 0x44A9D0 every frame.

**What [D static, data].** 0x44A9D0 plays the AutoPlay entry of the bank `gar_level` + level, 1 to 5;
the port takes the garage's phase as the level [I].
- **Bed:** the entry's first sample, a stereo loop, without position, on the Sense Of Speed group at
  0 dB (`fe_amb_loop`, minVol).
- **One-shots:** five slots, visited in turn, one per frame. If a uniform draw is below the entry's
  density (0.09, 0.09, 0.2, 0.5, 0.5) and the slot is free, 0x444670 draws a sample uniformly and
  plays it if (`rand` mod 10)/10 does not exceed the sample's probability (0.1 or 0.01).
- **Place:** per axis a radius between the spawn distances, then a coordinate within it, around the
  world origin. The Ambience group, the sample's maxVol (-3 or -10 dB) and the usual distance law
  apply. The listener is the camera.

**WIA [D from data].** The Xbox layout of IMA ADPCM. A four-byte prefix, as in WIP, then 36-byte blocks
per channel. A block starts with four bytes per channel: the predictor (i16), the step index and 0.
Groups of four bytes per channel follow, the low nibble first. A block holds 64 samples: the
predictor and 63 nibbles. The step index at the end of each block equals the next block's header in
all five banks (test `garage_banks_are_continuous_adpcm`).

**Port.** `garage_audio::Garage` decides, `garage_sound` plays, for the hosted garage behind the career
and Race Day pages. The bank is read on its own thread. The original draws per rendered frame; the
port draws 60 times a second, so the density does not depend on the frame rate [I]. The voices stop
when the screen fades out. Android shows no hosted garage and stays silent. Nobody has listened to it.

## 57. The place behind the wreck and results screens (2026-12-22, row 274)

Static; GRID was not launched.

**The original [O static].** Nothing about the world stops at a race's end:
- The cars and the audio manager keep updating after a finish and a wreck (§29).
- 0x4430C0, the replay level, touches groups 0 to 7 only. Crowd is group 11 and Ambience 12.
- The crowd's own update has a branch for the EndOfRace mode (0x4499A0): target excitement 1.3,
  smoothing 0.4, 30 reserved slots, cells behind the car kept, and the gasp held. That code has
  no use unless the stands sound behind the results.
- The EndOfRace row (§13.2) lowers Crowd by 3 dB and Ambience by 48 dB. So the birds and the
  wind go when the results appear and the stands stay. A wreck screen keeps the race's mode, so
  both stay there.

**The port.** `Listening::race_over` is the race freeze alone: no script end, start hold, pause or
failure (a replay pauses the race it shows, and that pause does not count). `crowd_sound::tick` and `ambience_sound::tick` go on while it holds, around the player's
standing car. The ambience also follows the car a replay shows, as the crowd did already; a replay
opened from the pause menu keeps the Paused mode's −48 dB. Both run on the fixed tick, as in the race.
The mix mode does the rest. Before this both fell silent with the cars.

**Test.** `location_ambience_plays_fades_and_pauses` (ignored, purchased data) goes on into a race
freeze and into the results: ambience and crowd sound at the freeze; in the results the ambience is
at most 5 % of that and the crowd still sounds; a pause and a failure stay silent.

**Open.** The cars. In the original they go on simulating, so their engines should idle behind
these screens. The port stops the vehicle ticks, and holding an engine at its last RPM would be
wrong. Whether the original's idle is heard there needs CAPTURE_BACKLOG row 41 (row 274). Nobody
has listened to the port's result.

## 58. The exhaust flame (2026-12-23, row 571)

Static reading of the unpacked executable and the shipped effect files. Pictures of the original
agree: a Supra on a touge (recorded on 23 December, six pictures a second) shows the same flame with a
white core while the throttle is tapped above about 5,500 rpm, again and again, and none below or at
steady throttle [V]. A full-throttle upshift is open (row 896).

**When [D static].** The backfire (0x451260) and the limiter cut (0x414970) write 8 to vehicle
+0x21DC when they start and 0xB when they end (§23, §54). The vehicle effects update 0x6758B0 calls
the reader 0x634C70 for each car nearer to the camera than `ignoreDist` (400 m in
`effects/tunePfx.xml`), shortened by the share of the particle peak in use. On 8, in any gear but
neutral, the reader starts the particle system `V_Exhaust` once at every exhaust emitter node of
the car, then sets the word to 9. In neutral it only sets 9.

**Where [V data, D static].** The nodes are `exhaust_emmitter`, `exhaust_b_emmitter`,
`exhaust_bl_emmitter`, `exhaust_br_emmitter` and the same names with a `2`, in the high-detail car
package (prefix `x0_`; a car may lack the prefix). 0x629A00 skips a node whose exhaust part has come
off (`attached` = 4) and one displaced too far by damage.

**What [V data].** `effects/particle_systems/V_Exhaust.xml`: five emitters for 0.1 to 0.2 s, all
turned by 180 degrees so that they blow backwards. Two are flames stretched along their flight
(`Fire1.tga`, four frames shown at 30 and 40 a second), three are camera-facing puffs (`SM41.tga`).
Particles live 0.06 to 0.13 s. Both groups (`sparks`, `basicAdditive`) are drawn with
`pfx_additive`: source alpha, one, no lighting. The emitters are relative: their particles move with
the car.

**Port.** `grid_tools::exhaust_flame::Trigger` runs the engine controller's RPM, shift, throttle,
backfire and limiter steps once per vehicle tick without sound data, because the mixer stops when the
sound does. `exhaust_flame.rs` in grid-app starts the system at the car's nodes and draws it, in the race
and in a replay (from the recorded engine values). The particle rules are those of
TYRE_SMOKE_RESEARCH.md §4. One mesh holds every car's flames.

**Differences.**
- The trigger draws its own random numbers, so an opponent's flame and its bang can fall at
  different moments [port]. The same holds for the player's random backfires.
- The start distance is always 400 m; displacement by damage does not stop a node.
- The held smoke `V_Exhaust_Smoke` (0x645440) belongs to the intros. 0x64FCF0 switches it on for
  every car in the race intro (setup_race_intro 0x59E3EA, not on Shibuya) and in the drift intro
  (0x59D179), and off in 0x584DF0 [I: the end of the intro]. The value it passes is the intro's
  `fake_car_speed` (+0xD0, `system/states.bin`: 1.0 in `race_intro`, 0 in the drift intros), and the
  rate is `smoke_emitter_rate` (3.0 and 2.0) [V data]. The port does not draw it
  (row 616).
- A run without an audio device shows no flame unless `GRID_EXHAUST_FLAMES` is set (developer
  build): the trigger needs the engine bank.

## 59. A dragging part, a flat tyre and a failing engine (2026-12-26, row 681)

Static, from the unpacked executable, the shipped `audio/*.bin` and offline renders. The original was
not run for this.

### 59.1 A dragging part makes no impact sound [D]

9D7FE0 keeps a hanging part above the road (VISUAL_DAMAGE_PARTS_RESEARCH.md, "Lines to the road") and
leaves mass x sliding speed in the part's body (+0x240, flag +0x40C). The per-frame pass 0x44E100
(§53.5) plays the impact of a body with that flag, yet it never sees it. The scheduler 0x89E7A0 runs
its tasks in ascending order:

| order | task | what it does to the flag |
| --- | --- | --- |
| 2 | 0xA00A40 (object `game+0x218C`, registered by 0x632B10): every car's 0x629F60, 0x9EE3E0, 0x9ED8E0, 9D7FE0 | sets it, and calls the contact effects 0x65CDE0 at once, which read it |
| 8 | "Physics Stage 1" (0x5E7F30, 0xA72930, 0xB7B850): 0xB0FC90 for every body, also of sleeping islands | clears it |
| 0x19 | audio manager 0x4549F0, 0x454620, 0x44E100 | reads it: set only for bodies that collided in the step |

A hanging part does not collide, so its flag is never set at order 0x19. There is no scrape loop
either: the rolling loop 0x454D60 is unreachable (§53.6). A hanging part is heard when it rattles
(`BumperDangling` and its kind, by the car's turning), slams or comes off.

F1854 had ported the pass with the impulse still set. Each variety then played again after its cooldown
of 0.1 to 0.3 s, 30 impacts in 5.6 s at 25 m/s. `PropWorld::rest_on_road` runs after the port's step and
no longer writes the impulse. Parts and wheels that lie or bounce on the road collide and sound as before.

### 59.2 The camera filter goes by mix group [D]

0x4283C0 puts Panel Coll, World Coll, Wheels, Skids, Displacement and Other Mech in InCarFilter, all other
groups in MainFilter (§39). In the cockpit MainFilter takes the InCar preset's whole Treble (-13 dB),
InCarFilter half. The port mixed all of `collision_sound` in one InCar voice, so the damaged engine
(Engine) and the opponents' hits, scrapes and tumbling (AI) were too bright in the cockpit. Now there are
two voices, and `FilterGroup::of` picks one by mix group. Outside the cockpit both filters are equal.

### 59.3 Sounds of failing parts [D]

| function | whose | when | sound | place, group |
| --- | --- | --- | --- | --- |
| 0x453C50 | player | engine level (+0xCDFC) above `DamageEscapeSteam` minVel 0.2 | loop `EscapeSteam`, -20 to -1 dB, x = (level + clamp(2(r - 0.5), 0, 1))/2, r the engine speed over its maximum | GearBox (+0x7D0), Gearbox |
| 0x43BED0 | player | the gear (+0x196C) changes while the gearbox level (+0xCE04) is above `DamageGear` minVel 0.7 | `GearDamage` by the level, with cooldown | GearBox, Gearbox |
| 0x4334B0 | every car | a tyre goes flat (+0x22E0 + i), once per wheel | `dam_wheelsep`, 0 dB, pitch 1 (0x426410) | the wheel, Wheels |
| 0x433380 | every car | a wheel comes off (+0x22E4 + i), once per wheel | the same | the wheel, Wheels |
| 0x4335C0 | every car | the car is terminally damaged (0x99A720) and the engine level is 1 | `dam_engblow`, 0 dB, pitch 1 (0x4262D0) | EngineBay, Engine |

Opponents use the AI group. **A flat tyre has no rolling sound of its own**: `RimRolling` and
`RimScraping` are at -48 dB in the shipped data and 0x453F90 and 0x4541E0 have no caller, nor has
`FlappingWheels` (0x43BF50, only from 0x448BC0, which nothing calls). After the burst the wheel sounds
through the ordinary tyre loops (TYRE_AUDIO_RESEARCH.md).

The engine failure needs level 1, and `standard.hdm`, which every car names, caps it at 0.8
([DAMAGE_SMOKE.md](DAMAGE_SMOKE.md)): in a normal race it is not heard, in the original either.

Port: `damage_audio::{Damage::steam, Failures}`, played by `collision_sound`. Differences: the steam stops
when the damage is gone (a flashback) and the original never stops it [I]; the two samples played by name
use the distances of the `EngineBlow` variety (corrected in §60.3) [I]; a car that is damaged before its first tick
is not heard to fail. The one-shots are kept for the replay with the car's hits; the steam runs from the
recorded engine level.

### 59.4 The three views, measured

`grid-damage-audio` plays each sound alone for 2 s on the Lacetti. Per view: mix group level / heard level
/ heard above 2.5 kHz, in dB (dBFS RMS). The player's own groups are heard from the Car listener, World Coll
from the camera.

| sound | filter | chase | bonnet | cockpit |
| --- | --- | --- | --- | --- |
| engine damage loop, its loudest | Main | -14.0 / -32.8 / -39.0 | -8.0 / -26.8 / -33.0 | -9.0 / -31.6 / -40.8 |
| steam, level 1 | Main | -23.0 / -40.8 / -48.5 | -18.0 / -31.3 / -39.0 | -10.0 / -26.1 / -36.7 |
| gearbox clunk, level 1 | Main | -23.0 / silent / silent | -18.0 / -40.1 / -54.4 | -10.0 / -32.8 / -51.0 |
| engine failure | Main | -14.0 / -30.0 / -38.7 | -8.0 / -23.9 / -32.6 | -9.0 / -26.9 / -39.3 |
| tyre burst, front wheel | InCar | -9.0 / -25.2 / -36.4 | -7.0 / -23.1 / -34.3 | -6.0 / -22.7 / -35.8 |
| rear bumper rattle, its loudest | InCar | -10.0 / -39.3 / -55.2 | -9.0 / -38.3 / -54.2 | -9.0 / -38.6 / -55.7 |
| (removed) dragging impact, hard | InCar | -8.0 / -22.9 / -32.3 | -7.0 / -21.9 / -31.3 | -7.0 / -22.9 / -34.9 |

- Gain at 5 kHz in the cockpit: 0.47 for Main, 0.69 for InCar, 1 in the other views. With the InCar filter the engine loop had
  -37.8 dB above 2.5 kHz in the cockpit instead of -40.8: 3 dB too bright.
- The Gearbox group is 13 dB louder in the cockpit than in chase, so steam is mainly a cockpit sound, and the
  clunk (8.91 m away in chase, preset `geardamage`) is not heard in chase at all.
- All levels are those of the original's group table, distance law and filter, computed, not compared by ear.

## 60. Extra damage sounds: what the game holds unused (2026-12-26, row 804)

The owner wants to hear a part that drags over the road, and a tyre burst that is no metal clang (listening
check of §59). The original has neither. `[sound] extra_damage` ("Extra damage sounds", on by default) adds
them; off, the race sounds as the original. Static, from the shipped files and the unpacked executable.

### 60.1 Samples and functions nothing uses [D]

Measured on the raw samples: the tonal share is the energy in lines at least 9 dB above the spectrum around them.

| sample | variety | length | character | in the original |
| --- | --- | --- | --- | --- |
| `dam_tyreblow` | none: `TyreBlow` names `dam_tyreflap` | 1.85 s | a bang below 600 Hz, then air; no lines | unused |
| `dam_wheelsep` | none, played by name | 0.42 s | even to 9 kHz, lines at 1.2, 2.7, 3.4, 5.1 kHz | a lost wheel, and a burst tyre (0x4334B0) |
| `dam_tyreflap` | `FlappingWheels` | 0.21 s | one thump at 107 Hz | 0x43BF50, dead; -48 to -40 dB |
| `dam_rimroll` | `RimRolling` | 2.3 s loop | lines at 400, 791 Hz; 59 % tonal | 0x4541E0, no caller; -48 dB |
| `dam_rimscrape` | `RimScraping` | 2.35 s loop | lines at 469, 938, 1953 Hz; 59 % tonal, steady | 0x453F90, no caller; -48 dB |
| `sp_sideroad` | `ScrapeSideRoad` | 2.55 s loop | hoarse, a hum at 59 Hz, no other lines | a car's side on the road |
| `sp_sidemetal` | `ScrapeSideMetal` | 2.82 s loop | bright (half above 4 kHz), no lines | unused: no road material names it |

0x448BC0 is the finished rule for a flat tyre: for each wheel whose tyre is flat it adds |angular speed
(+0x104)| x dt, and at every 6.28 it plays `FlappingWheels` at the wheel (0x43BF50) with the car's speed.
Nothing calls it.

### 60.2 Port (`extra_damage_audio`) [AUTHORED, from those samples]

| moment | sound | level, pitch |
| --- | --- | --- |
| a hanging part slides on the road (`PropWorld::rides`) | one loop per car and material | -16 to 0 dB, 0.85 to 1.2, over 1 to 25 m/s of the part's sliding speed |
| bumper, door, wing, bonnet: painted | the road material's own scrape info (`CarScrapeSideRoad`, on grass `CarScrapeSideOther`) | |
| chrome bumper | `CarScrapeSideMetal`, on grass and loose ground `CarScrapeSideOther` | |
| exhaust | `RimScraping`, on grass and loose ground `CarScrapeSideOther` | |
| a tyre bursts | `dam_tyreblow` | +6 dB, 1: at 0 dB the engine hid it at 1 to 3 kHz; a lost wheel keeps `dam_wheelsep` at 0 dB |
| a flat tyre turns | `FlappingWheels` once a turn (0x448BC0), at least 60 ms apart | -18 to -4 dB, 0.9 to 1.1, over 0.5 to 15 m/s |
| a flat tyre rolls on a hard surface | `RimRolling` | -22 to -8 dB, 0.8 to 1.25, over 2 to 40 m/s |
| its wheel slides (car speed less rolling speed) | `RimScraping` | -16 to -2 dB, 0.9 to 1.1, over 2 to 20 m/s |
| the rim of a worn tyre rolls on a hard surface (§60.4) | `RimScraping` | -12 to 2 dB, 0.85 to 1.1, over 2 to 30 m/s |

- A dragged part never plays an impact. Its loop swells in 30 ms and fades in 120 ms, so a part that bounces chatters.
- Groups: Panel Coll for the parts, Wheels for the wheels; AI for the other cars. All cars have them, and replays
  repeat them from the recorded contacts (`frame::Effects::touching`) and wheels.
- **Steel or plastic.** The car model names each mesh's material. "Shiny Metal" covers 40 to 100 % of a bumper's
  triangles on `cha` (front), `fmj` (front), `df3` (rear), `ply`, `bos` and `stk`, and at most about 12 % on every other
  car. A share from 25 % on is steel (`steel_bumpers`). "Bare Metal" does not tell: the modern prototypes'
  undertrays have it too.
- Own recordings take the place of a sample by their file name (`crates/grid-app/assets/sounds/README.md`).

### 60.3 Correction of §59.3: the distances of `EngineBlow` [D]

Its preset is named `1_100`, but holds minDist 5 and maxDist 100. The port had read 1 and 100 from the name and
used them for `dam_wheelsep`, so a burst tyre and a lost wheel faded from 1 m on (0.1 dB too quiet in the chase view, more for the other cars). It now takes the
variety's own distances, with the extra sounds on or off.

### 60.4 A flat tyre wears down to its rim [AUTHORED, the owner's idea and choice, 2026-12-27]

- **Wear** counts the metres a flat tyre rolls on the ground, times its load over 3 kN (0 to 3), and is full at 200 m.
  Not time: a car that stands does not wear its tyre. Sound only; the car drives as before.
- **Flapping** gets up to 6 dB louder until 40 % of the wear and dies down to its old level over the last 30 %.
- **Metal** comes through from 40 % on: `RimRolling` rises by up to 12 dB, and `RimScraping` starts 24 dB below its
  level (the last row of the table in 60.2) and reaches it at full wear. On grass and loose ground the metal is silent.
- A hop keeps the wear, and so does a flashback to a moment when the tyre was already flat (then up to the rewound
  distance too much). A whole tyre starts anew. A replay records it (`frame::Effects::worn`), so a jump in the replay
  hears the right stage.
- All cars have it. It is part of "Extra damage sounds"; off, the original plays.

## 61. The engine's timbre: our mixer against the original's library and recording (2026-12-27, row 72)

The owner still hears the engine as "artificial". Tested here: the resampler, the 16 ms gain steps, gear changes.

### 61.1 The same commands through the original's own library [V]

`grid-engine-backend` drives a car at full throttle through its gears, off and on again, writes what our mixer plays
and the same twelve voices as commands (start, pitch, gain, every 16 ms). `tools/play_engine_commands.c` gives the
commands to the original's `OpenAL32.dll` and `wrap_oal.dll` ("Generic Software", recorded digitally, at most 1.1 ms late).

- Cars `lac` (quiet) and `bos` (loud), chase and cockpit: each third-octave band from 150 Hz to 16 kHz agrees within
  0.4 dB, below 150 Hz within 0.8 dB. The linear resampler is the original's timbre, not a fault of the port.
- The library takes a new gain in 16 equal steps over 512 samples at 44.1 kHz (11.6 ms), a started voice from 0; a new
  pitch acts at once. Our mixer set a gain at the first sample of the block, a small step in the wave. The mixer now
  glides over 557 samples at 48 kHz (`GLIDE`); so do the starter, gearbox and whine voices (`mech_audio`).
- The steps were 18 to 24 dB below the engine in every band above 150 Hz, and a 62.5 Hz modulation from them is not
  measurable. The glide is the original's behaviour. It is hardly audible and does not explain "artificial".

### 61.2 Gear changes: the revs fall at once in both games [V]

The original's own data (captures of 18 October, car +0x1894 per physics step), full throttle:

| revs after / before the upshift | 1 to 2 | 2 to 3 | 3 to 4 | time |
| --- | --- | --- | --- | --- |
| original, `lac` and `bmw` | 0.584 | 0.749 | 0.807 | one physics step |
| original, an LMP1 car | 0.608 | 0.736 | 0.815 | one physics step |
| port, `lac` | 0.587 | 0.752 | 0.808 | one tick |

- What one hears is 0x422A40's smoothing: a quarter of the difference per drawn frame, 60 to 110 ms from 15 to 85 % of
  the drop at 60 frames a second. The port has the same rule per 16 ms tick. The pitch in F1737's recording takes 70 to
  125 ms, in our engine alone 60 to 70 ms by the same measurement. No difference in the drivetrain was found.
- At more frames a second the original's pitch falls faster; the port does not copy that.
- Gears 5 and 6 are not in the captures. Their rule is the same code (0x9B3F30, VEHICLE_GEARING.md).

### 61.3 Against F1737's recording [V, one car]

`lac`, chase, full throttle at equal revs: bands from 200 Hz to 6.4 kHz agree within about 1 dB, and the sound is
as tonal. Not compared, as no recording has them: idle, lifting off, a loud car, the cockpit.

The owner listened to our `lac` and `bos` before and after the change and accepted the engine as it is
(27 December 2026), so row 72 is closed.

## 62. Where every sound sits (2026-12-27, rows 876 to 879)

The owner asked whether each sound comes from its own place, left or right and, with HRTF, in front or behind.

### 62.1 The original's tyres [D]

456640 sets each wheel-audio object's position `W+1A0` every frame: the wheel's anchor (wheel record +0, x to the car's
left, z ahead) turned by the car's pose. For the player that is relative to the car (Car listener, §38); for the other
cars the car's position is added (camera listener). Every tyre voice starts and is moved there: roll 455410, peel and
slide 44F330, skid and scrub 44FE60, kick-up 4443D0. The other cars play wheel object 0 only, the rear left one.
The game gives OpenAL one mono source a voice, so a locked front left wheel is heard from the front left.

### 62.2 The port

| sound | before | now |
| --- | --- | --- |
| the player's tyres (roll, peel, slide, skid, scrub, kick-up) | four wheels mixed, at the car's centre | each wheel at its anchor |
| the other cars' tyres | the car's centre | wheel 0, as the original |
| a dragged part (§60, no original) | the middle of the front or rear end | where it touches the road, in steps of 0.1 m across and 0.2 m along |
| burst, lost wheel, flat tyre, rim | the wheel | unchanged |
| hits, scrapes, rattles, slams, glass, props, damage loops | their contact or part | unchanged |
| engine (with turbo and starter), exhaust (with backfire), gearbox, cockpit sounds; every car | one voice whose pan mixes engine and exhaust by level | with HRTF, quad, 5.1 and 7.1 each at its own emitter; in stereo unchanged |

- `tyre_audio::Mixer::wheels` gives one signal a wheel, `stereo::Spread` pans each in the output's layout (stereo, quad,
  5.1, 7.1, HRTF) and glides like every other voice. Each wheel's pan has the power of a centred voice, so the tyres
  are as loud as before; the reverb gets the same sum.
- A replay keeps a dragged part's contact beside its speed (`Touching`).
- In the chase view the four wheels are close together straight ahead; the difference is heard in the car.

- `engine_audio_continuous::Mixer::places` gives one signal for each of GearBox, Exhaust, EngineBay and Cockpit (the
  emitter indices of `mech_audio`); their sum is the old mix (up to rounding), and the camera's Treble filter runs on
  each. In stereo all four keep the old mixed pan, because the owner accepted that sound (row 72). For the player's own
  car the emitters lie on the middle line anyway; for a rival close beside the camera the original's engine and exhaust
  are a little apart in stereo too: row 888.
- While all places of a voice share one pan (engines in stereo), `Spread` pans their sum once, so stereo costs no
  extra pans.

### 62.3 Checks

- `a_wheels_sounds_come_from_its_corner_of_the_cockpit`: a sound at each wheel from the driver's seat is on its side in
  stereo and, rendered with HRTF, louder at the near ear and brighter from the front wheels than from the rear ones.
- `a_spread_voice_keeps_its_emitters_apart`; the wheels' order and sides on the Lacetti's own data in
  `source_launch_peels_then_rolls_reproducibly`.
- `wheel_pans_cost` (ignored test, release, one thread of a busy x86-64 server, best of five): a voice with one pan takes
  45 ns a frame in stereo and 86 ns with HRTF, one with four places 57 and 117 ns, one whose four places share a pan 48
  and 92 ns. Four places cost 0.06 % and 0.15 % of a core a voice. A single run before measured up to 0.64 %. Not
  measured on a phone: row 875.
- Recordings of one autopilot drive (Lacetti, Donington, one wheel locked after the other, full mix), wheels at their
  places against all at the car's centre: +0.1 dB in the cockpit in stereo, -0.1 dB there with HRTF, -0.2 dB in the
  chase view with HRTF. Without the engine banks (the wheels alone, cockpit), left minus right for front left, front
  right, rear right and rear left: before -6 dB for every wheel (the car's centre is right of the driver); now +3, -5,
  -5, +4 dB with HRTF and +1, -4, -5, +2 dB in stereo.
- `engine_and_exhaust_sound_at_their_own_places`: engine and exhaust reach their own outputs, each at its old level.
- The whole mix of one drive with engine and exhaust apart against the old single voice: stereo -0.2 dB (two runs of the
  same build differ as much), HRTF -1.4 dB in the cockpit and -0.9 dB in the chase view. The old voice was too loud
  there: a voice's HRTF gains must add up to √2, but `power_mix` kept the power, so one signal played from two directions
  came out up to 3 dB louder. In the cockpit the mix with HRTF was 0.8 dB louder than in stereo; it is now 0.4 dB quieter.
