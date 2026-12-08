# Spatial audio realism: approaches in racing games and middleware
Purpose: collect what racing games, audio middleware and acoustics research do for in-cabin vs exterior listening, distance, HRTF and master-bus processing, and turn it into ranked, general proposals for DRIG on top of the original GRID baseline (AUDIO_RESEARCH §39/§40).

Marking used throughout:
- **[S]** the linked source states this (summarised in my own words).
- **[S2]** stated, but known only from a search snippet or a secondhand summary, because the page itself could not be fetched.
- **[I]** my inference or a proposed value. No source gives it directly.
- **[O]** observed in the original game (AUDIO_RESEARCH).

Baseline from the original (AUDIO_RESEARCH §35, §39, §40, §43; observed in the original):
- **Cabin reverb.** While the audio camera is Internal, the game forces the EAX `InCar` preset on every frame: PreDelay 6 ms, Reflections −8.3 dB, late reverb −95 dB (effectively off), Decay 1.5 s, Damping 0.73, Treble −13 dB. The result is early reflections only, with the treble cut.
- **Zones.** The default reverb and the zone reverbs (Tunnel, BuiltUpTown, ...) switch instantly. Only the player car triggers them.
- **Routing.** Engine, exhaust, turbo, gearbox, crowd, ambience and AI go through `MainFilter`. Collision, wheel, skid and other mechanical sounds go through `InCarFilter` into the global reverb. Codriver, HUD and music stay dry.
- **No cabin filtering of the player engine.** The player engine has Treble 0 in every view: Bonnet, Internal and Chase.
- **Per-camera group levels (AUDIO_RESEARCH §2, `GroupModeVolumes`).** The original rebalances the layers per camera instead of filtering them. PC values in dB:

  | Camera | Exhaust | Engine | Turbo | Gearbox | Crowd | Ambience |
  |---|---|---|---|---|---|---|
  | Chase | −4 | −11 | −48 | −20 | −3 | −22 |
  | Internal | −7 | −6 | −11 | −7 | −9 | −26 |

  So in the cockpit the exhaust is quieter, the engine and turbo come forward, and the gearbox rises by 13 dB.
- **Crash duck (AUDIO_RESEARCH §13.1, the `Crashed` mix row).** A hard hit drops engine, exhaust, turbo, gearbox, wheels, ambience and sense-of-speed by 24 dB, and AI by 6 dB. The drop takes effect within one frame, holds for about 0.05 s and returns over 0.15 s from the race mix. It is already ported.
- **Distance filtering.** Only AI engines get a distance low-pass, `ai_engine_treble_db`. Its lowest GAINHF is 0.053, which gives about −12 dB at 1 kHz and −31 dB at 10 kHz.
- **Positioning.** No OpenAL distance model and Doppler factor 0. The game computes gain and pitch itself, and sources are listener-relative.
- **What this means [I].** The original already has a cabin cue (a short reflection layer with the highs cut), a per-camera layer balance, a short crash duck and a distance tone cue for AI. It has no transmission loss for the player car's own exterior sources, no diffuseness change, no limiter and no voice culling beyond its own gain curve.

---

## 1. In-cabin vs exterior listening in racing games

### Forza Horizon 5 / Forza Motorsport (Playground, Turn 10)
- **[S]** FH5, cockpit view: a reverb impulse response of the cabin plays from all directions and is pushed into the height channels. The goal is to convey the confined space of each cabin. Rain is heard on the roof. Ray-traced acoustics add ceiling reflections in tunnels.
  - The blog advises using spatial effects sparingly. It also says low frequencies are hard to localise, so directional effects should focus on mids and highs.
  - Source: [Dolby, Forza Horizon 5 blog](https://professional.dolby.com/en-in/gaming/blog/forza-horizon-5/).
- **[S]** Forza Motorsport (2023) recordings:
  - Turn 10 records each car with many channels, about 14 per recording, covering engine, intake, exhaust, turbo, hybrid, transmission and interior. One of these is a multi-channel interior mic used to simulate the interior.
  - Ray-traced audio reflections have been used since FM5.
  - QA checks that every camera view sounds right for the player and for AI.
  - Distant cars are meant to sound the way they would at that distance on the real track.
  - Mixing is done in a 7.1.4 Atmos room.
  - Sources: [Forza Motorsport audio Discord AMA](https://forza.net/news/in-the-garage-audio-discord-ama); [Real Sound interview, up to 12 microphones (Japanese)](https://realsound.jp/tech/2023/11/post-1475263.html).
- **[S]** Wiswell (FM5) treats the player car as the "lead actor" and gives it a centre-channel role like dialogue. FM5 was prototyped in Nuendo and built in FMOD Studio. Source: [Designing Sound 2014](https://designingsound.org/2014/08/11/vehicle-engine-design-project-cars-forza-motorsport-5-and-rev/).

### Gran Turismo 7 (Polyphony)
Second pass: both GT7 sources below were read in full from the owner's copies (§8). Third pass: the two Polyphony slide PDFs, which return HTTP 403 to automated fetches, were read from the owner's copies (§9).
- **[S] Recording and cabin IR (ASJ 2026 talk via GTPlanet).**
  - Polyphony records the engine on a hub dyno where possible, on a chassis dyno (tyre noise gets in) or, for race cars, on track with the recorder inside.
  - Microphones sit at the intake, in the engine bay, in the cabin, and at the exhaust at about 30 cm and about 5 m; the exhaust sound blends the two distances.
  - A cabin impulse response is measured per car (a sweep when possible, otherwise a balloon pop). The player car is convolved with it so the engine sounds muffled and coloured as in that cabin.
  - Playback (GTES) crossfades pitch-shifted RPM loops per microphone target. Each target has its own EQ driven by "property curves" (throttle, load) and is placed in the surround field according to the camera (cockpit, chase, roof).
  - Source: [GTPlanet 2026-09-25](https://www.gtplanet.net/polyphony-digital-explains-how-gran-turismo-7-engine-sounds-work-reveals-lotus-evora-and-amg-one-20260925/), owner's saved copy.
- **[S] ASJ 2026 slide deck (third pass, primary source for the item above).** The deck is the Polyphony invited talk at the 156th Acoustical Society of Japan meeting. Its slide text is vector glyphs, so the pages were rendered locally and read as images.
  - Recording targets: intake box, engine room, interior, exhaust close (about 30 cm) and far (about 5 m), other effects.
  - The cabin impulse response is used when mixing the player's own car, for an in-cabin feel. It is measured with an exponential sine sweep when time and equipment allow, otherwise with a balloon. A dry/wet demo is shown.
  - GTES signal chain:
    - car state (RPM, throttle, engine load) → property curves → effect parameters;
    - tracks → audio effects → sound panner, which receives the camera viewpoint → EQ and IR → output.
  - So the cabin EQ and IR are the last stage of the player-car chain, after the panner, and they follow the camera. One slide is titled sound design per camera view.
  - Late reverb uses two methods:
    - outdoors, convolution with recorded outdoor impulse responses;
    - in enclosed spaces such as tunnels, an artificial directional reverb whose reverb-time parameters reuse the image-source information; the output is 1st-order Ambisonics.
  - The engine synthesiser diagram shows up to 16 cylinder pulse generators, DC cut, delay, low-pass, a flow-noise generator, a crossover, an all-pass, a resonator and a digital waveguide. It is usable as one GTES track.
  - No numeric EQ, IR or reverb values are given.
  - Source: [asj2026_gt_sound.pdf](https://s3.amazonaws.com/gran-turismo.com/pdi_publications/asj2026_gt_sound.pdf), owner's copy.
- **[S] GDC 2024 talk (Kimura, Takeuchi, Minagawa), owner's video copy, slides read from frames.**
  - The balloon-pop cabin IR recording is shown; the mixing tool has a mix adjustment "for each camera view" (around 0:08–0:16).
  - The 3D sound engine outputs two kinds of bus: Ambisonics and channel-based (CBA).
  - A first trial sent everything through Ambisonics. The player engine then sounded "blurry": Ambisonics panning (which needs infinitely many channels to be ideal) could not keep the spatial resolution of the carefully designed channel mix. Polyphony moved the player car back to the channel-based bus and remastered it.
  - The final split:
    - channel-based: music, UI and the player car;
    - Ambisonics: effects that can lose some spatial resolution but need bus effects and 3D placement, for example opponent (NPC) cars;
    - object-based: effects that need sharp 3D placement (rain drops, an "emotion" sound).
  - **Early reflections:**
    - first-order image sources;
    - the reflector is found from the game's collision model near the midpoint between listener and car; the wall material gives a filter;
    - each image source gets its own pan, distance delay, attenuation, Doppler and directivity cone;
    - attributes are smoothed so fast cars do not glitch at surface discontinuities;
    - image sources start the engine loop at a random position, to avoid comb filtering and flanging against the direct sound.
    - Listed as future work: hills, foliage, higher orders, scattering.
  - **Late reverb:**
    - a directional feedback delay network (DFDN) with a 1st-order Ambisonics encoder;
    - six virtual loudspeakers sit at the vertices of an octahedron;
    - each virtual loudspeaker gets its own reverb time, computed by projecting the listener→image-source vectors onto its axis and averaging;
    - this gives anisotropic reverb in tunnels.
  - Source: [GDC Vault, GT7 sound](https://gdcvault.com/play/1034189/-Gran-Turismo-7-Sound), owner's local video (frames at 7:44, 32:56–49:24).
- **[S] GDC 2024 slide deck (third pass).** It confirms everything read from the video frames above and adds:
  - **Microphones:** intake DPA 4062, engine bay RODE NT5, exhaust close DPA 4011, exhaust mid Sony 100U, exhaust far Soyuz 013, interior Sennheiser AMBEO. Over 50 microphones were tested in 2015–19. Recording grew to 16 channels, on two synchronised Zoom F8 recorders.
  - **Mixing:** a harmonic enhancer or saturator only when a recording sounds dull, and no excessive effects. The implementation is adjusted per viewpoint, for replays and for custom parts.
  - **Bus trial:** the first trial put the player engine on 3rd-order Ambisonics.
  - **Image-source steps:**
    1. take the midpoint between listener and car;
    2. find the collision model there;
    3. take the spatial attributes from its normal and a filter from the wall material.
  - **DFDN:**
    - chain: input gains → delay lines → attenuation filters → feedback matrix → 1st-order Ambisonics encoder (after Alary et al. 2019 and ICASSP 2020);
    - per-direction RT: a coefficient times the mean projection of the listener→image-source vectors onto each octahedron axis;
    - motivation: anisotropic decay is audible (Alary 2021, JASA);
    - target spaces: tunnels.
  - **Engine synthesis:** an exhaust-pulse plus waveguide model of about 0.2 MB per sound, used since GT6.
  - Like the ASJ deck, it gives no RT coefficient, filter or EQ values.
  - Source: [GDC_2024_GT7_SOUND.pdf](https://s3.amazonaws.com/gran-turismo.com/pdi_publications/GDC_2024_GT7_SOUND.pdf), owner's copy.
- **[S]** GT7 renders to 360-degree virtual speakers with third-order Ambisonics on PS5. Source: [PlayStation editorial](https://www.playstation.com/en-gb/editorial/how-gran-turismo-7-harnesses-the-power-of-ps5/).
- **[I] Lesson for DRIG.**
  - Do not run the player car through the coarse spatial path. Polyphony kept it on a fixed channel mix with per-camera settings and gave the 3D path to opponents and the environment.
  - This matches the original GRID routing: the player engine has no per-view treble change and is positioned by the game itself (baseline).
  - It argues against binauralising the player engine through the 24-speaker HRTF without a check (P6).
  - The ASJ chain puts the camera-dependent EQ and IR after the panner. So the cabin colouring belongs at the end of the player bus, chosen per camera (P3) [I based on S].

### Project CARS (Slightly Mad Studios)
- **[S]** The helmet camera uses comb and low-pass filtering to imitate what the driver hears. The audio director says many players found this less exciting, even though it is accurate.
  - The game is built in FMOD and uses 100+ wave files per car.
  - Tyre sounds are exaggerated so players can read grip.
  - Source: [Designing Sound 2014](https://designingsound.org/2014/08/11/vehicle-engine-design-project-cars-forza-motorsport-5-and-rev/).
- **[I]** Lesson: realism in the cabin must not bury cues the player needs. Tyre/grip and collision sounds should keep their clarity even when the engine and exterior are muffled.

### Assetto Corsa Competizione (Kunos)
- **[S]** The exterior engine reflects off track-side boundaries, and the reverb grows in tunnels. Source: [Unreal developer interview](https://www.unrealengine.com/en-US/developer-interviews/assetto-corsa-competizione-leans-into-realism-to-create-the-ultimate-racing-sim).
- **[S2]** ACC uses FMOD, and its engine event takes 10+ parameters. This comes from a forum post and is secondhand.

### iRacing
- **[S]** Spatial reverb is in progress, with cockpit and global reverb and impulse responses tailored per track and per car. The core audio CPU cost was cut by more than 50% (2026). Sources: [Simulation Daily, March 2026](https://simulationdaily.com/news/iracing-future-developments-march-2026/); [The Chicane podcast](https://thechicanepodcast.buzzsprout.com/2361480/episodes/18209432-inside-iracing-s-2026-big-season-one-update).

### rFactor 2 / Le Mans Ultimate (Studio 397)
- **[S]** Cars ship separate cockpit and external sample sets (power/coast × inside/outside). The new sound engine's changelog lists proper cockpit filtering and environmental effects. Sources: [rF2 changelog](https://overtake.gg/news/rfactor-2-q2-content-release-and-patch-out-now.594/page/rfactor-2-changelog.131); [GTR2-style sound mod thread](https://overtake.gg/threads/thinking-about-making-a-gtr2-sound-mod.198995).
- **[S]** LMU v1.3.3 updated the interior sounds and fixed static and clipping over kerbs and at high revs. The second fix is the same class of defect as DRIG's clipping. Source: [bsimracing, LMU v1.3.3](https://www.bsimracing.com/le-mans-ultimate-update-v1-3-3-released/).
- **[S] rF2 "new 3D sound engine" (Q2 2022), which LMU inherits.**
  - Features: 256 simultaneous effects, environmental effects and filtering, cockpit filtering with open/closed cockpits detected automatically, surround output and HRTF for headphones.
  - Every car's ambient noise can be heard over the whole track.
  - Sources: [RaceSimCentral, 2022 Q2 update](https://racesimcentral.net/2022-q2-release-candidate-rfactor-2-update-includes-new-sound-engine-weather-re-work-and-more/); [Studio 397, 2022 review](https://www.studio-397.com/2022/12/2022-what-a-year-for-rfactor-2/).
- **[S] rF2 sound authoring guide (JSON events).**
  - Event types: bank, multibank, crossfade, loop, random, burst and others. Curves are driven by game variables such as RPM and throttle.
  - Each event may name an environment effect and a "direct path filter".
  - Attenuation uses a reference distance (where gain is 1), a roll-off factor and a 3-value directivity cone, with position and direction in car space.
  - Stereo samples are downmixed to mono so they can be panned.
  - Interior vs exterior is a multibank switched by a camera "in/out" key.
  - The guide documents no voice limit, priority or culling rule.
  - Source: [Studio 397 docs, Using the new sound engine](https://docs.studio-397.com/display/DG/Using+the+new+sound+engine).
- **[S]** LMU's December 2024 update fixed headphone initialisation, missing bass and HRTF selection, and added new interior engine samples for two cars. Source: [LMU patch notes](https://lemansultimate.com/december-update-patch-notes/).

### Codemasters (GRID lineage, F1, DiRT)
- **[S]** F1 22 used isolated tracks of intake, exhaust, turbo, transmission and cabin recorded at race events. Source: [Yahoo, F1 2022 audio](https://news.yahoo.com/f1-2022-uses-real-formula-one-race-day-audio-102534651.html).
- **[S]** DiRT Rally used interior microphones. Source: [Red Bull interview](https://www.redbull.com/ke-en/dirt-rally-interview-making-the-best-rally-sim).
- **[S] DiRT Rally (2015) cockpit and reverb.**
  - In the cabin view the exterior sound is filtered and an impulse response of a rally-car interior is applied, with an adjustable reverb amount.
  - Outdoors, forest impulse responses are mixed by how many trees surround the car.
  - Source: [PC Perspective, interview with Paul Coleman](https://pcper.com/2015/06/dirt-rally-chatting-with-paul-coleman-about-the-latest-codemasters-creation/).
  - **[I]** DiRT Rally 2.0 runs on the same Ego engine; no 2.0-specific statement was found.
- **[S] DiRT Rally 2.0 recording.** Engine, exhaust, turbo, transmission and cabin were recorded separately, inside and outside each car ([Wikipedia](https://en.wikipedia.org/wiki/Dirt_Rally_2.0)). Wwise is the middleware ([Wikipedia, Wwise](https://en.wikipedia.org/wiki/Wwise)).
- **[S] Codemasters microphone practice.**
  - DiRT Rally: DPA omni and cardioid mics on engine, exhaust, intake and gearbox, plus a cabin mic ([Audio Media International](https://audiomediainternational.com/codemasters-records-dirt-rally-audio-with-dpa-microphones/)).
  - Chris Jojo: an Ambisonic mic plus close mics, a cabin mic near the driver, folded down to 7.1 ([Sennheiser interview](https://www.sennheiser.com/en-gb/stories/pro-talk/chris-jojo)).
- **[S] Chris Jojo, DiRT recording practice (third pass, archived 2020 copy read in full).** Jojo is a Codemasters senior sound designer.
  - **Cabin capture:**
    - an AMBEO VR (Ambisonic) mic in the cabin, about 30 recording sessions a year;
    - a DPA 4011 close mic beside it for transients;
    - the cabin mic sits in a sweet spot as close to the driver's position as possible, where it also catches the transmission.
  - **Separating sources:**
    - impulse responses taken on the elevated cabin mics help separate the sources;
    - discrete mics per facet (engine bay, exhaust, induction), so each can be mixed or left out;
    - 20–40 dB pads on exhaust mics;
    - mainly DPA 4007, with MD 421-II and MKE 440 for exhaust detail.
  - **Output:** the Ambisonic material is kept inside a 7.1 matrix and folded down.
  - **Listeners:** younger players mostly use headphones; most others use a stereo TV or a soundbar; 7.1 is the best way to play.
  - Source: [Sennheiser Pro Talk, Wayback 2020-09-25](https://web.archive.org/web/20200925154138/https://en-us.sennheiser.com/protalkarticles-chris-jojo).
  - **[I] For DRIG:**
    - Codemasters, like Polyphony, builds the cockpit sound from an in-cabin recording plus a cabin IR, not from a generic filter;
    - DRIG has neither for GRID's cars, so P3/P5 stay a synthetic stand-in;
    - the mix must hold up on headphones, a stereo TV and a soundbar (P1).
- **[S]** GRID (2008) used Ambisonics on PS3/360. Source: [Wikipedia](https://en.wikipedia.org/wiki/Race_Driver:_Grid).
- **[I]** The PC build we reference uses EAX/OpenAL and does not do that.

### Others
- **[S]** MSFS 2024 recommends recording interior and exterior at the same time, and building a cockpit impulse response from a sweep played through a loudspeaker. Source: [MSFS 2024 SDK, recording audio](https://docs.flightsimulator.com/msfs2024/retail/sound/aircraft-audio/recording-audio/).
- **[S]** Arma Reforger has a vehicle "coverage" variable (0..1) that drives how muffled the outside is from inside a vehicle. Source: [Arma Reforger: Audio occlusion](https://community.bistudio.com/wiki/Arma_Reforger:Audio:_Occlusion).
- **[S]** BeamNG users report voice-budget problems when 8+ cars run full audio. Source: [BeamNG forum](https://www.beamng.com/goto/post?id=1019163).
- **NFS Shift (2009) / Shift 2 (2011), Slightly Mad Studios.**
  - **[S] Middleware (third pass, owner's copies of both pages).**
    - Shift runs on the Madness Engine with FMOD API 4.28, PhysX and Bink 1.9n.
    - Shift 2 runs on the Madness Engine with FMOD API 4.32, and has separate Master, Vehicle, SFX, Speech and Music volume controls.
    - This confirms the middleware only. It says nothing about the cockpit DSP.
    - Sources: [PCGamingWiki, Shift](https://www.pcgamingwiki.com/wiki/Need_for_Speed:_Shift); [PCGamingWiki, Shift 2](https://www.pcgamingwiki.com/wiki/Shift_2_Unleashed).
  - **[S]** A review calls the helmet-cam engine "muffled" ([Game Rant](https://gamerant.com/shift-2-unleashed-reviews/)).
  - **[I]** The closest technical statement is the same audio director's later Project CARS helmet cam (comb plus low-pass, above). Applying it to Shift is my inference.
  - **[S]** For Project CARS 2, the audio team names balaclava, radio earplugs and a full-face helmet as changing both the level and the frequency range a driver hears ([MCV interview](https://mcvuk.com/development-news/heard-about-project-cars-2/)).
  - No SMS or EA source describes the Shift filter types, voice counts, culling or limiter. Searched: Designing Sound, Game Developer and GDC Vault, MCV, Audio Media International, PlayStation Blog, NFS-Planet, PCGamingWiki and MobyGames.
  - **[S] Shift crash presentation.**
    - Shift 1 plays a sharp gasp from the driver before a collision and blurs the screen briefly after it ([Wikipedia, Gameplay](https://en.wikipedia.org/wiki/Need_for_Speed:_Shift)).
    - Shift 2 blurs the cockpit as speed rises; this is a visual effect ([PlayStation Blog 2011](https://blog.playstation.com/archive/2011/04/01/need-for-speed-shift-2-unleashed-designer-interview/)).
    - **[S2]** A GamesRadar review snippet says a crash leaves the ears ringing. The page did not load, and it may be about Shift 2.
    - EA's audio director describes distortion and synth "sweeteners" in the Shift cinematics, not in the in-game car mix ([Designing Sound 2010](https://designingsound.org/2010/02/23/charles-deenen-special-need-for-speed-exclusive-interview/)).
  - **"Shift cockpit recipe" (2026-12-08): an unsourced AI-generated hypothesis, assessed [I].**
    - The owner reports that another AI model wrote this step-by-step mixing recipe for a Shift-like cockpit; it was not taken from any source.
    - Its steps and numbers carry no weight as evidence about Shift or any other game, and none could be confirmed.
    - It is kept here only as a checklist of ideas. Each verdict below rests on DRIG's own data: the original [O], or the cited measurements [S].
    - Each step against the sources and the original:
    - *Separate layers, exhaust down, intake up, loud gearbox in the cockpit.* The original already does this through per-camera group levels: in Internal view the exhaust is 3 dB lower, the engine 5 dB higher and the gearbox 13 dB higher than in Chase [O]. Nothing to add.
    - *Low-pass at 3.5–5 kHz, 12 dB/octave, on exterior sounds.* This leaves 0.4–3 kHz untouched, where real cabins already lose 6–20 dB [S Putra, Esposito & Freeman]. It is closer to a helmet-free race car than to a road car. The P3 curve follows the measured shape; the lighter P3 preset covers the same ground.
    - *A +3–5 dB "boxy" peak at 150–250 Hz, with a cut at 400–500 Hz.* The measured cabin modes and booming sit lower, at 53–130 Hz [S COMSOL, Gupta]. P5 keeps 60/120 Hz.
    - *A 0.15–0.3 s reverb at 15–20% wet.* The original uses early reflections only, with the late reverb off [O], and measured cabin decay is too fast for a normal T60 [S]. Rejected; P5 keeps the original.
    - *Saturation and heavy bus compression (4:1–6:1) so the sound pumps.* This conflicts with P1, which removes clipping and keeps the limiter as a safety net. The only Shift evidence is a reader comment calling the engines too loud and distorted, under the Designing Sound interview. Rejected as a default.
    - *Duck the engine for 50–150 ms on a gear shift or an impact.* The original ducks on a crash: −24 dB, recovering over about 0.2 s [O]. A gear shift already dips the engine through the throttle cut in the engine model [I]. No extra shift duck is proposed.
    - *Crash shock: low-pass the whole mix down to 300–400 Hz on impact, recover over 1.5–2 s, add a sub drop and a 6–8 kHz ring.* Shift 1's crash presentation is visual blur plus a breath sound [S]; a ringing effect is [S2]. The numbers have no source. The idea becomes optional P8, on top of the original crash duck and off by default.

**Summary [I].** Every modern sim separates interior and exterior. They do it with separate recordings (Forza, GT7, rF2, Codemasters) or with filtering and convolution (GT7, Project CARS, rF2 cockpit filtering). GRID's PC content is mostly single-perspective samples, so DRIG must produce the cabin difference with DSP. That is the GT7/Project CARS route, without the per-car recordings.

---

## 2. Middleware: what they offer and what DRIG can reimplement

| Feature | Who | What the source says | Reimplementable in DRIG [I] |
|---|---|---|---|
| Obstruction / occlusion | Wwise, FMOD, CryEngine | **[S]** Obstruction affects the dry path only; occlusion affects dry and wet. Both drive volume and low-pass curves. [CryEngine Wwise doc](https://www.cryengine.com/docs/static/engines/cryengine-5/categories/23756816/pages/44964998), [CryEngine FMOD doc](https://www.cryengine.com/docs/static/engines/cryengine-5/categories/23756816/pages/44964950), [FMOD set3DOcclusion](https://bobthenameless.github.io/fmod-studio-docs/generated/FMOD_Channel_Set3DOcclusion.html) | Yes. A scalar 0..1 "cabin coverage" per voice, mapped to gain plus a filter. Cheap. |
| Transmission loss | Wwise Spatial Audio | **[S2]** TL 0..1 per surface or room; the maximum across crossed surfaces is used (2023.1). Portals give diffraction. [TL in Unreal](https://www.audiokinetic.com/en/blog/transmission-loss-practical-application-in-unreal/), [rooms and portals](https://audiokinetic.com/en/blog/rooms-and-portals-with-wwise-spatial-audio) (403) | Yes, for the cabin as a "room": exterior sources get the cabin TL when the listener is inside. |
| Virtual voices | Wwise, FMOD | **[S]** FMOD 2.03 "Managing resources" §9.1 (read from FMOD's CDN copy):<br>• A channel turns virtual when its audibility falls below `vol0virtualvol`, when the software-channel limit is exceeded (lowest priority first, then least audible), or when Studio steals its event.<br>• Audibility combines priority, volume, group volume, fades, sends, distance attenuation, DSP gain, 3D level and occlusion.<br>• A lower priority number is more important, and a lower-priority channel never steals from a higher one.<br>• FMOD recommends `FMOD_INIT_VOL0_BECOMES_VIRTUAL` with a threshold of about 0.001; the default is 0.<br>• Sizing: a few hundred to 1000+ virtual channels, 32–128 real (software default 64).<br>[FMOD resources (CDN)](https://d1s9dnlmdewoh1.cloudfront.net/2.03/api/managing-resources-in-the-core-api.html), [FMOD System API (CDN)](https://d1s9dnlmdewoh1.cloudfront.net/2.03/api/core-api-system.html), [FMOD virtual voices](https://documentation.help/fmod-studio-api/virtualvoices.html). **[S2]** Wwise: "below threshold", max instances, "kill if finite else virtual". [Wwise voices](https://www.audiokinetic.com/en/how-to-get-a-hold-on-your-voices-optimizing-for-cpu-part-1) | Yes. Rank voices by audibility, render the top N, keep the rest advancing silently and fade them back in. |
| Air absorption | Steam Audio (Apache 2.0) | **[S]** Three bands (0–800, 800–8000, 8000–22000 Hz). Gain = exp(−coef·d), with default coefficients 0.0002, 0.0017, 0.0182 per m. [air_absorption.cpp](https://github.com/ValveSoftware/steam-audio/blob/master/core/src/core/air_absorption.cpp), [bands.cpp](https://github.com/ValveSoftware/steam-audio/blob/master/core/src/core/bands.cpp), [direct effect](https://valvesoftware.github.io/steam-audio/doc/capi/direct-effect.html) | Yes, directly (formula and constants; Apache 2.0). |
| HRTF interpolation, spatial blend | Steam Audio | **[S]** Nearest or bilinear HRTF interpolation. A "spatial blend" fades toward a flat HRTF. Overlap-add convolution with a Tukey window over 1.25× the frame size; no explicit HRTF crossfade. [binaural_effect.cpp](https://github.com/ValveSoftware/steam-audio/blob/master/core/src/core/binaural_effect.cpp), [overlap_add_convolution_effect.cpp](https://github.com/ValveSoftware/steam-audio/blob/master/core/src/core/overlap_add_convolution_effect.cpp) | Yes. "Spatial blend" is exactly the knob for in-cabin diffuseness. |
| Occlusion / reflections / directivity | Resonance Audio | **[S]** Occlusion cuts the highs more than the lows. Separate spatialised early reflections and a late reverb. Source directivity (alpha, sharpness). [Resonance concepts](https://resonance-audio.github.io/resonance-audio/discover/concepts.html) | Directivity is a good fit for exhaust vs intake (rear vs front lobe). |
| Designer multipliers | Project Acoustics | **[S]** Occlusion multiplier, wetness adjustment in dB, decay time multiplier, outdoorness (−1..+1). [What is Project Acoustics](https://learn.microsoft.com/en-gb/gaming/acoustics/what-is-acoustics), [Unreal/Wwise design tutorial](https://learn.microsoft.com/de-DE/gaming/acoustics/unreal-wwise-design) | The pattern fits: expose a few global multipliers in `[sound]` settings rather than per-track data. |
| Attenuation settings | Unreal | **[S]** Air absorption as LPF/HPF interpolated over a distance range. Non-spatialised radius (the source bleeds to 2D near the listener). Focus azimuth with distance, priority and volume scales. Occlusion LPF with an interpolation time. Priority attenuation by distance. Reverb send by distance. [Unreal sound attenuation](https://dev.epicgames.com/documentation/en-us/unreal-engine/sound-attenuation-in-unreal-engine) | Yes. "Non-spatialised radius" is a ready-made model for the cabin: sources close to the listener become partly 2D. |
| Doppler | Unreal, practice | **[S]** Unreal's Doppler node has an intensity and a smoothing interpolation speed ([API](https://dev.epicgames.com/documentation/unreal-engine/API/Runtime/Engine/USoundNodeDoppler)). Developers report a tuned mapping sounds better than the raw formula ([Unreal forum](https://forums.unrealengine.com/t/audio-engine-thread/87288/24)). Roblox needed scale ×6 for a convincing fly-by ([devforum](https://devforum.roblox.com/t/realistic-doppler-effect-aeronautica/3171754)). | The original computes pitch itself (§32). Any Doppler must layer on top, smoothed and clamped. |
| Master mixing | Wwise HDR, Mastering Suite, Frostbite | **[S]** DICE HDR audio is numerically equivalent to limiting on loudness values; sounds are prioritised rather than competing. Frostbite's master unit has a high-pass, shelves, a compressor and a clipper, with presets for home cinema / hi-fi / TV. [Frostbite HDR](https://ea.com/frostbite/news/how-hdr-audio-makes-battlefield-bad-company-go-boom), [Adaptive mixing in Frostbite](https://www.slideshare.net/slideshow/adaptive-mixing-in-frostbite/3128152); **[S2]** [Wwise HDR](https://www.audiokinetic.com/en/blog/wwise-hdr-overview-and-best-practices-for-game-mixing), [Mastering Suite](https://www.audiokinetic.com/en/blog/the-story-behind-the-mastering-suite) | Yes. A small master chain plus an output preset (speakers / headphones / phone). |
| Envelopment / source size | FMOD spatializer | **[S]** FMOD's spatializer has three settings:<br>• Envelopment sets the extent at any distance. Auto mode uses min extent 0° and a sound size of twice the min distance.<br>• A large sound size spreads the source into envelopment; a small one is a point source.<br>• Min extent clamps the narrowest spread.<br>[FMOD glossary (CDN), "Spatializer Effect"](https://d1s9dnlmdewoh1.cloudfront.net/2.03/studio/glossary.html) | Yes. Extent maps onto the existing pairwise pan as a spread width. |
| Dolby Atmos | FH5 | **[S]** Height channels carry the cabin reverb and rain on the roof (Dolby blog above). | Not available on the current output path; binaural elevation can stand in. |

**[I]** Conclusion: no middleware licence is needed. The useful parts are small DSP blocks and parameter conventions: a 3-band air absorption, an occlusion/TL scalar driving a shelf, a spatial blend/extent, virtual voices, and a master chain. They fit the existing `audio_mix`, `speaker_pan` and `binaural` modules.

---

## 3. Distance modelling

- **[S] Physics.** ISO 9613-1-type atmospheric absorption values (as tabulated on Wikibooks, page flagged "dubious", but consistent with ISO), 20 °C, 70% RH, in dB/km: 63 Hz 0.09; 125 Hz 0.34; 250 Hz 1.13; 500 Hz 2.80; 1 kHz 4.98; 2 kHz 9.02; 4 kHz 22.9; 8 kHz 76.6. At 10 °C, 8 kHz rises to about 117 dB/km. Sources: [Wikibooks, outdoor sound propagation](https://en.wikibooks.org/wiki/Engineering_Acoustics/Outdoor_Sound_Propagation); [ISO 9613-1](https://www.iso.org/standard/17426.html).
  - **[I]** At 500 m: 8 kHz −38 dB, 4 kHz −11 dB, 1 kHz −2.5 dB. At 1000 m: −77, −23 and −5 dB.
  - Combined with spherical spreading (−6 dB per doubling: 10 m → 500 m is −34 dB), an opponent at 500 m+ should be a dull, quiet rumble.
  - DRIG's listening test heard opponents at 500–1300 m. This points to too slow a gain fall-off, missing absorption, or both, on top of the original's treble curve.
- **[S] Steam Audio coefficients.** 0.0002/0.0017/0.0182 per m (amplitude exponent) give, per km, about 1.7 dB, 14.8 dB and 158 dB for the low, mid and high bands.
  - **[I]** That is stronger than ISO at 20 °C in the high band. It is a game-tuned value, and it makes distant sources dull faster.
- **[S] Forza intent.** Distant cars should sound as they would at that distance on the real track (Forza AMA, §1).
- **[S] Voice limits.** FMOD and Wwise cap real voices and virtualise the rest, ranked by audibility and priority (§2). BeamNG shows what happens without a cap (§1).
- **[S] Unreal patterns.** Priority attenuation by distance and reverb send by distance: distant sources become wetter relative to dry (§2).
- **[I] Choppiness.** The likely causes are:
  - per-frame gain or filter coefficient steps without per-sample ramps;
  - voices hard-starting or stopping as they cross a cull radius;
  - instant reverb-zone switches.
  Every scalar parameter (gain, cutoff, pan) needs a short ramp (about 5–20 ms), and culling must fade.

---

## 4. HRTF engineering

- **[S] Switching thresholds (Hoffmann & Møller 2008).** Directly switching HRTFs produces clicks. The minimum audible time switch (MATS, delay jumps) was about 5–9.4 µs. The minimum audible spectral switch (MASS) was about 4–48 degrees, depending on direction.
  - So ITD/delay must be updated smoothly and far more finely than the spectral filters.
  - Crossfading filter outputs is equivalent to interpolating the filters.
  - Source: [Hoffmann & Møller, Acta Acustica 2008 (AAU repository PDF)](https://vbn.aau.dk/ws/files/227876620/2008_Hoffmann_and_M_ller_AAA_b.pdf).
  - **[I]** For DRIG's Woodworth ITD, interpolate the delay per sample with a fractional-delay line rather than once per block. The spectral bands can update per block with a linear crossfade.
- **[S] Frequency-domain crossfade.** Franck (AES 2014) does the crossfade inside the frequency domain, which suits partitioned convolution. Source: [AES e-lib 17372](https://www.aes.org/e-lib/browse.cfm?elib=17372).
- **[S] Low-frequency handling.** A patent describes split-band binaural rendering: highs go through the HRTF, lows bypass it, with delay matching ([US patent PDF](https://image-ppubs.uspto.gov/dirsearch-public/print/downloadPdf/12707223)). Genelec Aural ID applies its spatial processing only below a set frequency limit ([Genelec blog](https://www.genelec.com/-/blog/confident-headphone-mixing-of-low-frequencies)). FH5 says lows are hard to localise (§1).
  - **Second pass: what open renderers actually do [S, source code read].** None of them sends bass mono or skips the HRTF below a crossover. The crossovers in their code are of three other kinds:
    - *Ambisonic dual-band (max-rE) splits:*
      - Resonance Audio shelves at 690/1250/1831/2423/3022 Hz for orders 1–5 (`ambishelffilter.m`), applied to its shipped SH-HRIRs;
      - Omnitone 0.2.2 at 690 Hz;
      - ADT at 400 Hz (slider 200–800), ATK FoaPsychoShelf at 400 Hz [S2];
      - SAF's loudspeaker decoder at 800 Hz.
    - *MagLS phase cutoff:*
      - SAF switches from least squares to magnitude-only fitting at 1.5 kHz for any order;
      - the MagLS literature recommends about 2 kHz [S2, DAGA 2021], and masked MagLS gives N·c/(2πr), about 680 Hz for first order [S, arXiv 2501.18224].
    - *Subwoofer bass management:* IEM SimpleDecoder uses Linkwitz–Riley low and high passes at 100 Hz (range 20–300 Hz).
  - **Object renderers keep the lows inside the HRTF.**
    - Steam Audio applies the HRTF full-band. Its 0/800/8000 Hz bands drive propagation and EQ only. It offers a sphere-model ITD in place of the measured phase.
    - 3D Tune-In uses near-field/ILD biquads plus a separate ITD delay, with no low-frequency branch.
    - Resonance's near-field shelf crosses at 1 kHz.
  - Sources:
    - [Steam Audio](https://github.com/ValveSoftware/steam-audio) (`core/src/core/bands.cpp`, `hrtf_database.cpp`) and its [issue #619](https://github.com/ValveSoftware/steam-audio/issues/619);
    - [Resonance Audio](https://github.com/resonance-audio/resonance-audio);
    - [Omnitone 0.2.2](https://raw.githubusercontent.com/GoogleChrome/omnitone/0.2.2/src/foa-phase-matched-filter.js);
    - [SAF](https://github.com/leomccormack/Spatial_Audio_Framework) (`saf_hoa_internal.c`);
    - [IEM Plugin Suite](https://git.iem.at/audioplugins/IEMPluginSuite);
    - [ATK](https://depts.washington.edu/dxscdoc/Help/Classes/FoaPsychoShelf.html);
    - [3D Tune-In paper](https://pmc.ncbi.nlm.nih.gov/articles/PMC6411112);
    - [DAGA 2021](https://pub.dega-akustik.de/DAGA_2021/data/articles/000533.pdf);
    - [masked MagLS](https://arxiv.org/html/2501.18224v1).
  - **Not found:** any shipping renderer with a true low-frequency HRTF bypass. The split-band idea above appears only in the patent and the Genelec product.
  - **[I] For DRIG:**
    - DRIG's binaural path is a 24-virtual-speaker sum, which is closer to an ambisonic decode than to a per-object HRTF. Its rumble and comb colouring at the bottom come from summing many full-band speaker filters.
    - Two general options follow from the sources:
      - (a) keep the HRTF full-band but drive the lows from the object's own ITD rather than from the speaker sum;
      - (b) a bass-management-style split at about 100–120 Hz (4th-order Linkwitz–Riley, which sums flat). The low band is then delayed per ear by the source's ITD, not sent true mono, and gain-matched to the HRTF's DC gain.
    - The first pass's 150–250 Hz guess has no source behind it and is withdrawn.
- **[S] MagLS cut-on (Schörkhuber, Zaunschirm & Höldrich, IEM, DAGA 2018; third pass, owner's copy).**
  - Method: the binaural decoder fits the HRTFs with phase (least squares) below a cut-on frequency, and magnitude only above it, with a smooth transition.
  - MUSHRA-like test, 7 listeners:
    - frontal sources showed no significant difference from the reference with a cut-on above 1.5 kHz;
    - lateral sources needed at least 2 kHz;
    - by signal: speech 2 kHz, drums 3 kHz, pulsed noise 4 kHz.
  - The authors conclude that 2 kHz suffices for natural signals, consistent with duplex theory.
  - Source: [DAGA 2018](https://pub.dega-akustik.de/DAGA_2018/data/articles/000301.pdf).
  - **[I] For DRIG:**
    - this is the phase/magnitude boundary of an Ambisonics or virtual-speaker-to-binaural decode, a different boundary from the 100–120 Hz bass split above;
    - if the 24-speaker sum is ever replaced by a spherical-harmonic decode, use MagLS with a cut-on of about 2 kHz;
    - raise it to 3–4 kHz if impacts and other impulsive sounds lose their direction.
- **[S] Externalisation.** Early reflections roughly 20–80 ms after the direct sound help sounds appear outside the head, the contralateral ear most. Spectral detail matters in the direct path but much less in the reverberant part. Sources: [DAGA 2019](https://pub.dega-akustik.de/DAGA_2019/data/articles/000396.pdf); [Applied Sciences 2019](https://www.mdpi.com/2076-3417/9/3/460); [Meta Reality Labs, room divergence pilot](https://research.facebook.com/file/1268695427274070/Towards-determining-thresholds-for-room-divergence--A-pilot-study-on-perceived-externalization.pdf); [PMC review](https://pmc.ncbi.nlm.nih.gov/articles/PMC3846779).
- **[S] Steam Audio** offers SphereITD/full-phase options and a "spatial blend" toward a flat response (§2). The blend is the mechanism for in-cabin diffuseness.
### 4.1 Headphone and HRTF equalisation (second pass)
- **[S] Diffuse-field (DF) EQ is the accepted reference for headphone binaural.**
  - Schärer & Lindau (AES 126, 2009) treat DF headphone EQ as the proposed standard. Re-seating the headphones moves notches near 8.5–9 kHz. Regularised inverse filters with a high-pass rated best. Source: [TU Berlin PDF](https://www2.users.ak.tu-berlin.de/akgroup/ak_pub/2009/Schaerer_2009_Evaluation_of_Equalization_Methods_for_Binaural_Signals.pdf).
  - **[S2]** Larcher, Jot & Vandernoot (AES 105, 1998) favour DF over free-field equalisation for headphone 3D displays ([AES e-lib 8322](https://www.aes.org/e-lib/browse.cfm?elib=8322)).
  - **[S]** SAF's `diffuseFieldEqualiseHRTFs` equalises an HRTF set against its solid-angle-weighted average ([saf_hrir.h](https://raw.githubusercontent.com/leomccormack/Spatial_Audio_Framework/master/framework/modules/saf_hrir/saf_hrir.h)).
- **[S] Game SDKs normalise level only; none applies a spectral headphone curve.**
  - Steam Audio offers HRTF normalisation None or RMS (similar loudness from all directions, relative to the frontal HRIR) and a volume correction in dB. There is no DF EQ step. ITD uses a sphere with a 9 cm head radius. Sources: [phonon.h](https://raw.githubusercontent.com/ValveSoftware/steam-audio/master/core/src/core/phonon.h), [hrtf_database.cpp](https://raw.githubusercontent.com/ValveSoftware/steam-audio/master/core/src/core/hrtf_database.cpp).
  - libmysofa normalises a loaded set by frontal energy (a gain, not an EQ) ([loudness.c](https://raw.githubusercontent.com/hoene/libmysofa/main/src/hrtf/loudness.c)).
  - Resonance Audio uses first-order SH-HRIRs from a SADIE KU100 dummy head ([SADIE](https://www.york.ac.uk/sadie-project/GoogleVRSADIE.html)).
  - The Meta XR audio docs assume headphones and offer an "HRTF intensity" control, but no headphone EQ ([Meta XR audio features](https://developers.meta.com/horizon/documentation/unity/meta-xr-audio-sdk-features/)).
  - Windows Sonic works with any headphones and leaves distance, filtering and reverb to the game ([Microsoft Learn](https://learn.microsoft.com/en-us/windows/win32/coreaudio/spatial-sound)).
  - Sony Tempest launched with 5 selectable HRTF profiles ([Abbey Road](https://www.abbeyroad.com/news/abbey-roads-mirek-stiles-explores-the-tempest-3d-audio-tech-for-sonys-ps5-2780)).
  - **[S2]** DTS Headphone:X ships per-headphone tuning profiles, 450+ models in 2019 ([Engadget](https://www.engadget.com/2019-09-27-dts-sound-unbound-spatial-audio-pc-games.html)).
  - **[S2]** Dolby Atmos for Headphones has Near/Mid/Far binaural render modes, Mid by default ([Production Expert](https://www.production-expert.com/production-expert-1/mixing-dolby-atmos-on-headphones-a-professional-guide)).
- **[S] Headphone target vs content.**
  - Meta Reality Labs (Engel et al., AES 2019) found that a generic headphone compensation reduced colouration and improved quality and distance perception of non-individual binaural renders, about as much as individual compensation ([PDF](https://research.facebook.com/file/2997998423773876/The-effect-of-generic-headphone-compensation-on-binaural-renderings-.pdf)).
  - Engel et al. (AES AVAR 2020): listeners preferred a flat, calibrated headphone for binaural content but the Harman target for stereo content ([PDF](https://research.facebook.com/file/283503763627038/Listener-Preferred-Headphone-Frequency-Response-for-Stereo-and-Spatial-Audio-Content.pdf)).
  - **[S2]** The Harman target (Olive, Welti & McMullin, AES 134/135, 2013) comes from a loudspeaker in a listening room measured on a mannequin. It was preferred over the ISO DF and free-field curves for stereo ([AES 16768](https://aes.org/publications/elibrary-page/?id=16768), [AES 17042](https://aes.org/publications/elibrary-page/?id=17042)).
- **[I]** What this means for DRIG's binaural path: use DF-equalised HRTF magnitudes and level-normalise to the front. Apply no Harman curve inside the binaural path; the user's headphone or OS EQ handles that.

### 4.2 Near-field (sources under 1 m)
- **[S] Rigid-sphere model (Duda & Martens 1998, head radius 8.75 cm).**
  - The low-frequency ILD is below 3 dB at 100 head radii.
  - It exceeds 10 dB at 2 radii (about 17.5 cm) and 20 dB at 1.25 radii (about 11 cm) for a lateral source.
  - It depends on range only below about 5 radii (44 cm).
  - ITD grows at most about 26% (≈146 µs), so ITD is a weak range cue.
  - Source: [eScholarship](https://escholarship.org/uc/item/48m5k072).
- **[S] Brungart & Rabinowitz, "Head-Related Transfer Functions in the Near Field" (AFRL-HE-WP-TR-2001-0171, DTIC ADA399561; third pass, owner's copy).** KEMAR measurements at 0.12, 0.25, 0.5 and 1 m, plus a sphere model:
  - **ILD:** rises sharply for lateral sources inside 1 m, most of all inside 0.5 m.
    - A lateral source at 0.12 m gets more than 10 dB of low-frequency gain at the near ear and about 5 dB of loss at the far ear.
    - With an ILD JND of about 0.8 dB, the change from 1 m to 0.125 m spans up to about 15 JNDs at 500 Hz and 30 or more at 3 kHz.
  - **ITD:** stays roughly constant, about +100 µs from 1 m to 0.12 m.
  - **Monaural HRTFs:** change by at most about 1 dB between 1 and 10 m, and fast inside 0.5 m. The pinna part does not depend on distance.
  - **Spectrum:** as a source approaches, lows rise faster than highs, so a close source sounds low-passed.
  - This report is the source of the earlier [S2] JASA 1999 claim and confirms it.
  - Source: [DTIC ADA399561](https://apps.dtic.mil/sti/citations/ADA399561).
- **[S2]** Kan, Jin & van Schaik (JASA 2009): a sphere-model distance filter beat plain level scaling up to about 60 cm. The URL is listed in "Sources that could not be reached".
- **[S] Resonance Audio near-field.**
  - Below 1.0 m (minimum 0.1 m) it adds a near-field gain of 1/d − 1, capped at ×9.
  - The gain is applied through the pan gains, with a +6 dB low shelf below 1 kHz on that path.
  - The Unity component has it off by default, with gain 0–9 (default 1).
  - Sources: [constants_and_types.h, distance_attenuation.cc, near_field_processor.cc](https://github.com/resonance-audio/resonance-audio/tree/master/resonance_audio); [ResonanceAudioSource.cs](https://raw.githubusercontent.com/resonance-audio/resonance-audio-unity-sdk/master/Assets/ResonanceAudio/Scripts/ResonanceAudioSource.cs).
- **[S] Other renderers.**
  - Meta applies near-field below about 0.5–1 m: a per-ear HRTF lookup plus a head-shadow filter. No numbers are published ([Meta blog](https://developers.meta.com/horizon/blog/near-field-3d-audio-explained/)).
  - Steam Audio has no near-field code (hrtf_database.cpp above).
- **[I] Relevance.** In a racing game only cockpit sources (driver-side window, mirrors, intercom) are this close. The player's own car is better kept off the HRTF path (GT7 lesson, §1), so near-field modelling is low priority. The DTIC data agree: inside 0.5 m only the lateral ILD and the low-frequency balance change, and ITD needs no change.

---

## 5. Master bus

- **[S] Loudness targets (ASWG-R001 v1.10, August 2013, Sony Worldwide Studios Audio Standards Working Group; owner's copy of the primary document).**
  - Home platforms: average loudness normalised to −24 LKFS, tolerance ±2. Portable platforms: −18 LKFS ±2.
  - True peak at most −1 dBTP, measured to ITU-R BS.1770-3 and EBU Tech 3341. Loudness range is measured to EBU Tech 3342.
  - Measure the whole mix (not dialogue, effects or music alone) for at least 30 minutes, across a representative cross-section of gameplay.
  - Measure stereo and surround; down-mixing must keep the same average loudness.
  - Version 1.10 lowered the target from −23 to −24 LKFS to match ATSC and ARIB. LKFS and LUFS are the same unit.
  - Earlier secondhand summary, now superseded: [Youlean](https://youlean.co/?p=26839).
- **[S]** EBU R128 uses −1 dBTP as the maximum true peak ([EBU R128](https://tech.ebu.ch/docs/r/r128-2014.pdf)). Measurement is per ITU-R BS.1770 ([BS.1770-5](https://www.itu.int/dms_pubrec/itu-r/rec/bs/R-REC-BS.1770-5-202311-I!!PDF-E.pdf)).
- **[S] Limiter.** Godot's hard limiter predicts peaks to avoid overshoot ([Godot docs](https://docs.godotengine.org/en/4.5/classes/class_audioeffecthardlimiter.html)). Frostbite's master unit ends with compression and clipping (§2). LMU had to fix clipping at high revs (§1).
- **[S] DC blocker.** H(z) = (1 − z⁻¹)/(1 − R z⁻¹). JOS uses R = 0.995 in example code. Choosing R = 1 − 2π·fc/fs places the corner at fc; one Rust crate defaults to 5 Hz. Sources: [JOS, DC blocker](https://ccrma.stanford.edu/~jos/filters/DC_Blocker.html); [math-dsp dc_blocker.rs](https://docs.rs/math-dsp/0.5.11/src/math_audio_dsp/dc_blocker.rs.html).
- **[S] Ducking and prioritising.** DICE prioritises sounds rather than letting them compete, through HDR loudness windows (§2).
- **[I] Rumble and hiss.**
  - Rumble: likely sub-20 Hz content, DC from asymmetric samples or filters, and FDN low-frequency build-up.
  - Hiss: likely high-band noise in the reverb tail or from many summed high-passed virtual speakers.
  - A 20–30 Hz high-pass on the master and a high-frequency damping check in the FDN are the general fixes. The exact cause needs a measurement, not a guess.

---

## 6. Real vehicle interior acoustics

- **[S] Interior vs exterior (Putra et al. 2014).** Interior SPL is about the same as exterior below about 400 Hz, because low frequencies come in through the structure. Above about 400 Hz the outside-to-inside difference grows with frequency.
  - The engine's 2nd order dominates the low end (e.g. 66.7 Hz at 2000 rpm for a 4-cylinder).
  - The tyre "horn effect" adds 10–20 dB near 1 kHz outside.
  - Source: [ASEAN Engineering Journal, Putra et al.](https://journals.utm.my/aej/article/download/15419/6931/47167).
- **[S] Firewall (Autoneum / KU Leuven, Forum Acusticum 2026).** The bare composite dash's transmission loss is about 26.5 dB at 250 Hz and about 31.5 dB at 500 Hz, with a dip near 500 Hz. Below about 500 Hz, structure-borne paths dominate. Source: [Forum Acusticum paper](https://dael.euracoustics.org/confs/fa2026/data/articles/000170.pdf).
- **[S] Side glass, in-car (Pyper 2000, SAE 2000-01-2728, full paper from the owner).**
  - Setup: Volvo S80, laminated 4.96 mm vs tempered 4.85 mm front side windows, binaural head in the front passenger seat, 72–161 km/h, plus runs beside a heavy truck.
  - Laminated glass lowered interior noise by about 2–6 dB in the 2–6 kHz bands. The paper's conclusion claims a gain from about 1 kHz to 8 kHz and above; below about 1–2 kHz the two glasses were alike.
  - The articulation index rose a few points (for example 86.0% vs 82.6% at 72 km/h). Taping the door and window seals did not change the result, so the glass, not the leaks, set the high-frequency path in this car.
  - The paper quotes a speech handbook: about 60% of speech power lies at 63–500 Hz but only about 5% of intelligibility; 1–8 kHz carries about 60%, with consonants at about 1.5–4 kHz.
  - Source: [SAE 2000-01-2728](https://saemobilus.sae.org/content/2000-01-2728) (paywalled; owner's copy).
- **[S] Side glass, lab transmission loss (Esposito & Freeman 2002, SAE 2002-01-1993, full paper from the owner).**
  - Automotive side glass is about 3.2–6 mm thick, most often 4–5 mm.
  - Below about 1.6 kHz only mass matters: damping does not help. The coincidence dip moves down as glass gets thicker.
  - Laminated glass averages about 4 dB more TL in 2–6 kHz with about 12% less mass; 2–6 kHz is where wind noise and speech clarity matter.
  - Transmission loss in dB, digitised from the vector figures (±1 dB, flat panels in a lab; seals and leaks in a real door lower it) [S values, digitisation by me]:

    | Band (Hz) | 800 | 1k | 1.25k | 1.6k | 2k | 2.5k | 3.15k | 4k | 5k | 6.3k | 8k | 10k |
    |---|---|---|---|---|---|---|---|---|---|---|---|---|
    | 3.2 mm monolithic | 29 | 30 | 32 | 33 | 33 | 34 | 30 | 28 | 25 | 28 | 32 | 34 |
    | 4 mm monolithic | 31 | 32 | 34 | 34 | 34 | 31 | 29 | 27 | 31 | 33 | 35 | – |
    | 4 mm laminated | 30 | 31 | 33 | 33 | 34 | 34 | 33 | 33 | 33 | 37 | 42 | 45 |
    | 5 mm monolithic | 32 | 33 | 35 | 35 | 33 | 31 | 29 | 31 | 35 | 37 | 38 | 37 |

  - Source: [SAE 2002-01-1993](https://saemobilus.sae.org/content/2002-01-1993) (paywalled; owner's copy).
- **[S] Glass physics.** The coincidence frequency of glass is about 12 400 / thickness(mm) Hz, about 3.1 kHz for 4 mm, consistent with the table's dips. One patent's target TL rises about 9 dB/octave from 800 to 2000 Hz, then about 3 dB/octave ([US5478615](https://patentimages.storage.googleapis.com/9a/90/e6/5ddced2c0b47ba/US5478615.pdf)).
- **[I] Polycarbonate.** Race-car windows are often polycarbonate (density about 1.2 g/cm³, against 2.5 for glass). At the same thickness the mass law gives about 6 dB less TL. Its coincidence frequency lies higher, so the 2–5 kHz dip moves up. No measured race-window TL was found.
- **[S] Booming (Gupta, Gautam & Jain 2014, SAE 2014-01-1974, full paper from the owner).**
  - Booming is structure-borne noise in about 20–300 Hz.
  - In a B-segment hatchback at full throttle in 5th gear, coupled structure–cavity modes at 53 Hz (about 1500 rpm) and 67 Hz (about 2000 rpm) followed the 4-cylinder 2nd engine order.
  - The rear seat was louder than the front by about 6 dB(A) at 53 Hz and about 8 dB(A) at 67 Hz. Panel modes: backdoor about 60 Hz, front roof about 128 Hz.
  - Damping on the backdoor and a 1 kg mass on the roof cut about 5 dB(A) and 3 dB(A) at the rear seat, and about 2.5 dB(A) at the front.
  - Source: [SAE 2014-01-1974](https://saemobilus.sae.org/content/2014-01-1974) (paywalled; owner's copy).
- **[S] Race-car cockpit levels (second pass).**
  - **NASCAR (NIOSH, JOEH 2005).** A dosimeter on the roll bar beside the driver's helmet read Leq 114 dB(A), maximum 128 dB(A), in practice with traffic. Pit lane at racing speed: Leq 116 dB(A), peaks of 140 dB. Drivers wore custom earmolds with speakers under the helmet. Driver doses were 50–900 times the daily limit. Sources: [CDC Stacks PDF](https://stacks.cdc.gov/view/cdc/189807/cdc_189807_DS1.pdf), [NIOSH bulletin](https://www.cdc.gov/niosh/bulletin/2010/racecars.html).
  - **Group C prototypes (1985 German study, cited in the NIOSH paper).** 117–125 dB(A) in the cockpit against 130 dB(A) at 5 m outside, so the closed race cockpit removed only about 5–13 dB broadband.
  - **Australian classes (World Safety Journal, 2016), 8-hour-normalised driver doses.** V8 Supercar 112 dB(A); open-cockpit Formula Ford 101–104; touring and saloon classes 83–97. One class had a raw 20-minute race Leq of 102–105 dB(A). C-weighted peaks reached 146 dB in 16 of 20 races. Source: [WSJ June 2016 PDF](https://worldsafety.org/wp-content/uploads/2016/11/WSO-WSJ-June-2016.pdf).
  - **[S2]** Polycarbonate glazing is several dB weaker than glass at low frequencies and about equal or better at high frequencies ([SAE 2017-01-1817](https://saemobilus.sae.org/papers/two-component-injection-molding-a-noise-countermeasure-polycarbonate-glazing-2017-01-1817), abstract).
  - Not found publicly:
    - an octave-band spectrum at the ear inside any race car;
    - rally, GT or endurance in-car levels;
    - any acoustic effect of a roll cage or stripped interior.
- **[S] Helmet insertion loss (motorcycle helmets; no car-racing helmet data exists publicly, and FIA 8860 has no acoustic requirement as far as found).**
  - Full-face helmet on a head-and-torso simulator, visor closed, 1/3 octaves (Terzioglu 2026):
    - 100–315 Hz are amplified, worst −4.1 dB insertion loss at 250 Hz;
    - +6.3 dB at 800 Hz, 26.2 dB at 8 kHz, 34.3 dB at 20 kHz;
    - broadband 12.2 dB(A) with the visor closed, 8.3 dB(A) open; the visor adds 3–7 dB between 800 Hz and 8 kHz.
    - Source: [Applied Sciences 2026](https://www.mdpi.com/2076-3417/16/19/9872).
  - **[S2]** Three helmets (Młyński & Kozłowski 2009): about 0 dB below 250 Hz, then 8–9 dB per octave above 500 Hz to about 30 dB at 8 kHz ([PubMed 19744370](https://www.pubmed.gov/19744370/)).
  - **[S]** Wind noise under a helmet rises about 15.5 dB per doubling of speed above about 25 m/s, and 300–400 Hz dominates the A-weighted level ([Lower et al., ISVR PDF](https://generic.wordpress.soton.ac.uk/isvr-new/wp-content/uploads/sites/422/2022/07/mcyclesioa.pdf)). Under an open-face helmet the spectrum peaks at 200 Hz or below and falls about 10 dB per octave from 250 Hz to 8 kHz ([Brown & Gordon 2011](https://benthamopen.com/contents/pdf/TOACOJ/TOACOJ-4-14.pdf)).
- **[S] Earplug attenuation per octave.**
  - A motorsport custom earplug with a 24 dB filter: 23 dB at 125 Hz, 22 at 250 Hz, 23 at 500 Hz, 25 at 1 kHz, 31 at 2 kHz, 23 at 4 kHz, 37 at 8 kHz (SNR 24) ([Phonak Serenity Motorsport datasheet](https://cdn.shopify.com/s/files/1/0362/9999/7323/files/Phonak_Serenity_Motorsport_datasheet.pdf)).
  - **[S2]** Racing in-ear radio earpieces are sold with single-number ratings only, about NRR 29.
- **[I] What the race-car data implies.**
  - A race cockpit is barely quieter than outside in broadband terms (5–13 dB) because its low end is not cut at all.
  - The driver's ear signal is shaped mostly by the helmet: a slight lift at 100–300 Hz and about −25 to −30 dB by 4–8 kHz.
  - Earplugs are nearly flat (about 22–25 dB up to 1 kHz). A game's mix normalises a flat cut away, so only the helmet's tilt is worth modelling.
  - Radio and intercom reach the ear through the earpieces, past the helmet, so the codriver stays dry. This also matches the original routing.
- **[S] Tyre and wind.**
  - Tyre/road noise peaks around 1 kHz ([Tire Technology International](https://www.tiretechnologyinternational.com/features/case-study-passenger-comfort-and-road-surface-noise-analysis.html)).
  - Tyre and aero noise overlap at roughly 350–900 Hz, and aero dominates above roughly 100–130 km/h ([NATO STO EN-AVT-287](https://www.sto.nato.int/publications/STO%20Educational%20Notes/STO-EN-AVT-287/EN-AVT-287-11.pdf); [arXiv 2207.02120](https://arxiv.org/pdf/2207.02120)).
- **[S] Cabin room acoustics.**
  - A typical cabin is about 3.35 m³, with the first modes near 111 and 130 Hz ([COMSOL car cabin model](https://doc.comsol.com/6.1/doc/com.comsol.help.models.aco.car_cabin_acoustics/car_cabin_acoustics.html)).
  - Classic T60 is often not valid in cabins because energy decays very fast ([Archives of Acoustics](https://acoustics.ippt.pan.pl/index.php/aa/article/view/4290)).
- **[I] What this implies.**
  - The cabin is not a reverb room. It is a short, dense, damped set of early reflections (which the original's InCar preset already approximates) plus a low-frequency modal boost around 100–130 Hz.
  - Exterior sources reach the ear through a low-pass-like transmission curve: flat to about 400 Hz, then −25 to −35 dB by 2–4 kHz.
  - Race cars (thin panels, no insulation, often polycarbonate windows) sit at the lighter end of this range. The only public race-cockpit figure (Group C, 5–13 dB broadband) supports roughly half the road-car dB. No race-car band data was found.
  - The flat-panel glass TL (about 28–35 dB, dip at 2.5–5 kHz) is an upper bound for a sealed road car. A real cabin also leaks through seals, the firewall and the floor.

---

## 7. Proposals for DRIG

Rules for all proposals:
- Each is a shared mechanism driven by camera, distance and per-voice group, with no track- or car-specific data.
- The original's behaviour stays the default baseline. Every new stage has a setting that bypasses it, for A/B tests against the original.
- Values are starting points to tune by matched listening tests. Unless marked [S], they are [I].

### P1. Master bus safety chain (fixes clipping, rumble, part of the hiss). Highest priority.
- **Chain order:** DC blocker → high-pass → limiter → output.
- **DC blocker:** one pole, R = 1 − 2π·5 Hz/fs (≈ 0.99929 at 44.1 kHz) [S formula, I value].
- **High-pass:** 2nd-order Butterworth at 25 Hz (range 20–30 Hz) on the master and on the reverb return [I].
- **Limiter:**
  - look-ahead peak limiter with a ceiling of −1 dBTP [S] (or −1.0 dBFS sample peak with 4× oversampled peak detection if true peak is too costly [I]);
  - look-ahead 2–5 ms, attack equal to the look-ahead, release 50–150 ms with program dependence [I];
  - stereo- or multichannel-linked gain, so the image does not shift.
- **Loudness:** pre-limiter gain staging toward about −24 LUFS integrated for desktop and −18 LUFS for the phone build [S ASWG-R001: −24 ±2 home, −18 ±2 portable, ≤ −1 dBTP]. Validate over a 30-minute representative session, as ASWG-R001 asks [S]. The limiter is a safety net and should not be working constantly [I]. Add a debug meter (momentary and short-term LUFS, gain reduction) to the audio diagnostics so it can be checked.
- **Playback devices (third pass) [S Jojo, I check]:** Codemasters balances its mix for headphones, stereo TVs and soundbars, with 7.1 as the best case. Check the limiter and the LUFS targets on all three, not only on studio headphones.
- **Baseline note:** the original has no limiter; OpenAL simply clips. Adding one does not change the intended mix below the ceiling.

### P2. Distance model: absorption, gain floor, max distance, virtual voices (fixes distant opponents at 500–1300 m and choppiness)
- **Keep `ai_engine_treble_db`** as the original's tone curve. Add a 3-band air absorption on top (low < 800 Hz, mid 800–8000 Hz, high > 8 kHz), using Steam Audio's exp(−coef·d) with coefficients {0.0002, 0.0017, 0.0182}/m [S]. As an option, use ISO 20 °C/70% values interpolated to the band centres [S]. Implement as low/high shelves with per-sample ramped gains [I].
- **Distance gain:** check the effective roll-off against an inverse-distance law with reference 5–10 m. Then add a fade window: full model up to about 250 m, then a smooth fade to −∞ by 400–500 m [I]. GRID races rarely need an engine audible beyond 500 m. A per-group override covers crowd and ambience, which have their own logic.
- **Virtual voices:**
  - rank opponent engine voices each frame by estimated audibility (gain × absorption × occlusion) plus a priority bias (nearest 2 and the car directly behind get a bonus) [S pattern, I values];
  - render the top 8 real voices (option: 6 on phone, 12 on desktop) [I];
  - the rest keep their phase and RPM state but output nothing;
  - fade in or out over 50–100 ms when a voice changes state [I];
  - drop a voice below −60 dB relative to the player engine [I; FMOD's ~0.001 ≈ −60 dB].
- **Ramps everywhere:** every per-voice gain, pan, cutoff and send gets a 10 ms linear or one-pole ramp per sample [I]. This is the general fix for choppiness and does not depend on any track.
- **Doppler (optional, later):** the original computes pitch itself with Doppler factor 0. If added, use a scale of 0.5–1.0 of the physical ratio, velocity smoothed over about 100 ms, and the pitch ratio clamped to 0.8–1.25 [I]. Off by default to keep the original's sound.

### P3. Per-camera listener model: "cabin coverage" and transmission filter (the audible cockpit vs outside difference)
- **One scalar per frame, `cabin_coverage`:** 1.0 for Internal/cockpit, about 0.6 for Bonnet [I], 0 for Chase and outside. Ramp it over 150–300 ms on a camera switch [I]. This is the same idea as Arma Reforger's coverage variable and Wwise transmission loss [S].
- **Which voices it applies to:** the player car's exterior sources (exhaust, engine, intake, turbo, tyres, wind) and all opponent and ambient voices. It does not apply to codriver, HUD, music, or sounds that are already "in the car".
- **Transmission curve at coverage 1:**
  - 0 dB below 400 Hz;
  - −6 dB at 800 Hz;
  - −12 dB at 1.6 kHz;
  - −18 dB at 3.2 kHz;
  - about −22 dB at 6 kHz and above.
  This is the light, race-car end of the §6 data [I based on S data]. Implement as a low-shelf/high-shelf pair or a 2-pole low-pass at about 1.2 kHz plus a high shelf. Scale the dB values by `cabin_coverage`.
- **Where the stage sits (third pass):**
  - GT7 applies a per-car cabin IR and EQ at the end of the player-car chain, after the panner, chosen per camera view [S ASJ 2026 deck].
  - DiRT Rally applies a rally-car interior IR in the cabin view [S PC Perspective].
  - So in DRIG the transmission filter and the P5 cabin layer run as the last per-camera stage of each bus, after panning, rather than per voice before it [I]. One filter per bus is also cheaper than one per voice.
  - Neither deck gives curve values, so the numbers above stay [I].
- **Second-pass check of the curve against sources:**
  - *Below 400 Hz, 0 dB: kept.* Interior and exterior SPL match there [S Putra].
  - *Total size: kept as a race-car upper bound.* The Group C cockpit removed only 5–13 dB broadband [S NIOSH-cited study].
    - Laboratory glass TL is 28–35 dB from 800 Hz to 10 kHz [S Esposito & Freeman]. That is a sealed-panel figure; a race car leaks through the firewall and floor and often has polycarbonate windows, about 6 dB weaker [I from mass law].
    - So −22 dB at the top is already strong. A lighter preset (about −15 dB at the top) suits open-wheel and prototype cars [I]. Choose it from a general per-car-class value, not per car.
  - *No coincidence dip.* The glass dip at 2.5–5 kHz (TL down to 25–29 dB for 3.2–5 mm mono glass) is real [S Esposito & Freeman]. Its depth is under 6 dB and its frequency depends on thickness, so a smooth curve is the safer general choice [I].
- **Optional "helmet" stage [I based on S], off by default:**
  - shape: about +2 dB at 100–300 Hz, 0 dB at 500 Hz, then about −8 dB per octave to −25/−30 dB at 4–8 kHz [S Terzioglu 2026; S2 Młyński & Kozłowski 2009];
  - it applies to every sound except codriver and radio, which reach the ear through earpieces [S Pyper speech band, original routing];
  - earplugs are about flat and the master gain makes up for them, so they are not modelled [S Phonak];
  - default off and at most a partial depth, because a "muffled" cockpit drew criticism for NFS Shift and Project CARS tuned its helmet effect for readability [S review, S Project CARS].
- **Per-group offsets [I]:**
  - exhaust: full curve, since it is far behind the cabin;
  - engine/intake: curve minus 3 dB of loss in the low-mid band, plus a structure-borne low boost of +2–3 dB at 60–200 Hz, because the firewall passes lows;
  - tyres: curve, keeping 1 kHz no more than −6 dB so grip stays readable (the Project CARS lesson [S]);
  - wind: above about 100 km/h, a rising roof/pillar noise layer, if a wind sample exists.
- **Interaction with the original:** these sounds currently go through `MainFilter` with Treble 0, so the original applies no filter here. The transmission filter is new realism on top.
  - The per-camera group levels stay as they are [O]. The curve adds tone, not overall level: it starts at 400 Hz, so the original's level balance carries over. Tune the curve with the group levels in place, so that, for example, the exhaust is not lowered twice.
  - The mechanical sounds already on `InCarFilter` keep the original routing.
  - Expose `[sound] cabin_filter = original | realistic`. With `original`, coverage has no effect.

### P4. In-cabin diffuseness: direction less sharp (owner request)
- **Speaker pan:** at coverage c, blend each voice's pairwise pan toward a diffuse spread. For example, extent = 30° + c·150° [I], so the source smears across neighbouring speakers, or mix (c × 0.6) of the voice into all speakers at equal power [I]. Keep a residual direction (c·0.6 rather than 1.0) so a car alongside is still placed left or right.
- **Binaural:** use Steam Audio's "spatial blend" toward a flat HRTF [S mechanism], with blend = c × 0.5 [I]. Also reduce ITD and ILD by the same factor, so cabin sources sit nearer to the head.
- **Exterior views (chase, TV):** coverage 0 and full directional rendering. The fade spread drops to the FMOD-style minimum extent, which keeps nearby sources from collapsing to a point [S mechanism].
- **Low frequencies:** below about 100–120 Hz (the P6 split), reduce the inter-speaker difference in every view. Keep the ITD in binaural mode, so this is not true mono. Lows are hard to localise [S FH5]. Bass management and object renderers keep low-frequency timing rather than mono [S IEM, Steam Audio, 3D Tune-In].

### P5. Cabin early-reflection and modal layer, extending the original InCar
- **Keep the original's InCar preset** (PreDelay 6 ms, Reflections −8.3 dB, late reverb off, Treble −13 dB) exactly as the baseline [O]. It already gives most of the "small room" cue.
- **Add [I]:**
  - feed the cabin reverb send from the exterior voices with gain c × (−12 dB), so the engine also excites the cabin reflections, as in FH5's cabin IR from all directions [S];
  - 4–6 taps at 1.5–6 ms (cabin dimensions 0.5–2 m), spread across speakers or binaural directions for envelopment;
  - a small low-frequency resonance on the cabin path, which stands in for the cabin and panel modes:
    - *first pass:* one peak of +3 dB, Q 2, at about 120 Hz [S COMSOL 111–130 Hz];
    - *second pass:* the booming region is wider. Booming in road cars sits between 20 and 300 Hz, with engine 2nd-order peaks near 53/67 Hz, panel modes near 60 and 128 Hz, and up to +6/+8 dB(A) at the rear seat [S Gupta 2014];
    - so use two gentle peaks, about +2 dB at 60 Hz and +3 dB at 120 Hz with Q 1.5–2. Scale them by coverage, and tie the lower one to engine-RPM 2nd order only if a later listening test asks for it [I];
  - no long tail, since cabin T60 is very short [S].
- **Option for later:** a generic convolution cabin impulse response. Not per car, because GRID has no recordings.
  - GT7 convolves a per-car cabin IR, measured with an exponential sine sweep or a balloon [S ASJ 2026, GDC 2024].
  - Codemasters also takes IRs in the cabin [S Jojo].
  - DRIG has no per-car IRs, so it stays one generic IR per car class [I].
- **Option for exterior views [I based on S GT7]:** first-order image-source reflections from nearby collision geometry (walls, barriers, buildings).
  - Recipe [S GDC 2024 slides]:
    1. take the listener–car midpoint;
    2. find the collision geometry there;
    3. take the reflection direction from its normal and a filter from its surface material.
  - Give each reflection its own pan, delay, attenuation, Doppler and directivity cone, smooth all of them, and randomise the start offset of looped sources against combing [S GDC 2024]. It uses the track collision mesh, so it is general for all tracks. It is costlier than the rest of P5, so it comes after P1–P4.

### P6. Binaural quality fixes (HRTF mode)
- **Keep the player car off the coarse path (GT7 lesson) [I based on S]:**
  - GT7 first put the player engine on 3rd-order Ambisonics, then moved the player car to a channel-based bus because that made it "blurry"; NPC cars stay on Ambisonics [S GDC 2024 video and slides];
  - the original GRID player engine also sits on its own routing with Treble 0 [O];
  - so in HRTF mode, render the player car's own sources with a direct pair of HRTF filters (or plain stereo in cockpit), not through the 24-virtual-speaker sum. Opponents keep the sum.
- **Low-frequency handling (revised) [I based on S]:**
  - *first pass:* a 200 Hz bypass to mono, now withdrawn (no source);
  - *source finding:* no open renderer bypasses the HRTF for lows. Object renderers keep the lows inside the HRTF with a separate ITD; bass management splits at 100 Hz with Linkwitz–Riley filters [S Steam Audio, 3D Tune-In, IEM; §4];
  - *proposal:* a 4th-order Linkwitz–Riley split at 100–120 Hz. Send the low band per ear with the source's own ITD and the HRTF's DC gain, not through the speaker sum; the high band goes through the existing path. This removes the bottom-end comb colouring of the 24-speaker sum without moving the image. Bypass setting for A/B.
- **Decoder cut-on (third pass) [S MagLS, I for DRIG]:** keep any virtual-speaker or spherical-harmonic decode phase-accurate below about 2 kHz and magnitude-only above it (§4). This is separate from the 100–120 Hz split, which stays [I].
- **ITD interpolation:** per-sample fractional-delay interpolation, never jumps [S MATS 5–9 µs]. Spectral band gains crossfade linearly over one block (≤ 10 ms) [S equivalence of output crossfade and filter interpolation; I duration].
- **Externalisation in exterior views:**
  - a light early-reflection set at 20–60 ms, −15 to −20 dB, slightly decorrelated per ear, stronger toward the far (contralateral) ear [S range, I levels];
  - this is the "light room reflection" the owner mentioned;
  - fade it out as cabin coverage rises; P5 takes over there.
- **Headphone and HRTF EQ (revised) [I based on S]:**
  - diffuse-field-equalise the HRTF set once, offline, and normalise the frontal RMS so mono and binaural levels match [S §4.1: SAF, Steam Audio, Schärer & Lindau];
  - no Harman target on top: listeners preferred a flat headphone for binaural content and Harman only for stereo [S Engel 2020 in §4.1];
  - a per-headphone EQ stays a later user option. Game SDKs only level-normalise and ship no headphone EQ [S §4.1].
- **Near-field [I], low priority:** only the codriver, HUD and helmet sounds sit inside 1 m, and they are not spatialised.
  - If needed later, use Resonance's scheme: near-field gain 1/d − 1 capped at ×9, with a +6 dB shelf below 1 kHz [S §4.2].
  - Third pass: the DTIC measurements show that only the lateral ILD changes inside 0.5 m (near ear up, far ear down, lows most), while ITD stays constant [S §4.2]. So a lateral low-frequency ILD term is enough and the ITD model needs no near-field change [I].

### P7. Reverb zone crossfade (optional realism over the original)
- **[O]** The original switches zone presets instantly.
- **[I]** Option: crossfade between the old and new reverb parameter sets over 300–500 ms, or run two reverb instances and crossfade their outputs. Default stays `original` (instant), so the reference A/B keeps the original's sound.
- **[I based on S] Later:** GT7 uses two late-reverb methods [S ASJ 2026 and GDC 2024 slides]:
  - outdoors, convolution with recorded outdoor impulse responses;
  - in tunnels, a directional FDN with 6 octahedron directions and a 1st-order Ambisonics output. Each direction's RT is a coefficient times the mean projection of the image-source vectors on that axis.
- **[I] For DRIG:**
  - the original's zone presets play the role of the outdoor reverb and stay;
  - a directional variant is worth it only for tunnels and street canyons;
  - drive it from the same collision probes as the P5 image sources, so it is general for all tracks;
  - cheap version: weight the reverb return toward the directions where geometry is close;
  - left for after P1–P6.

### P8. Optional impact shock on top of the original crash duck (idea from an unsourced AI-generated recipe)
- **[O] Baseline:** the `Crashed` row: −24 dB on the car groups, hold about 0.05 s, return about 0.15 s. It stays unchanged and is the default.
- **[I] Option, off by default:** on a hit above the original's crash threshold, add a master low-pass that drops to about 400–800 Hz and opens again over 0.5–1.5 s. Scale its depth and length with the collision impulse, so that it is general for all cars and tracks. Codriver and HUD stay unfiltered.
- **[I] Not proposed:** a tinnitus tone and a sub-bass drop. They have no source for any racing game, and the ringing is only an [S2] review snippet. Add them only if the owner wants them after an A/B test.
- **Sources:**
  - Shift 1 crash presentation [S Wikipedia];
  - ringing [S2 GamesRadar];
  - the values come from the AI-generated recipe in §1 and have no source. They are starting points for an A/B test only [I].

### Validation plan [I]
- **Fixtures:** for each proposal, record matched clips per camera (chase vs cockpit) on 3 representative tracks: a street circuit with buildings, an open circuit, and one with a tunnel. Use 3 cars: a road car, a GT and an open-wheel or prototype.
- **Measure:** true-peak maximum, integrated LUFS, gain reduction share, the level of the farthest audible opponent at 300/500/1000 m, and the interior/exterior spectral difference per octave.
- **Report:** numbers, not only impressions, alongside the owner's listening notes.

---

## 8. Owner materials (second pass, 2026-12-08)

The owner supplied these files in the machine-local research folder (`local/research/spatial-audio/owner-2026-12-08/`, never committed). This doc keeps only summaries and digitised numbers.

| File | Used for | Result |
|---|---|---|
| Pyper 2000, SAE 2000-01-2728 (PDF) | §6 glass, speech bands | Text read. Figures 3–7 are raster images; summarised from the text only. |
| Esposito & Freeman 2002, SAE 2002-01-1993 (PDF) | §6 TL table, P3 | Text read; Figs 1–2 digitised from the vector drawing (±1 dB). |
| Gupta, Gautam & Jain 2014, SAE 2014-01-1974 (PDF) | §6 booming, P5 | Text read; the acoustic-mode table and the spectra are images, not extracted. |
| GTPlanet GT7 article, 2026-09-25 (HTML) | §1 GT7 | Read in full; the [S2] GT7 claims are now [S]. |
| GDC 2024 GT7 sound talk (MP4, 61 min, no subtitle track) | §1 GT7, P6 | About 70 frames read as downscaled contact sheets; key slides at full resolution. The speech was not transcribed. |
| ASWG-R001 v1.10 (PDF, re-downloaded) | §5, P1 | Primary text read; it replaces the Youlean summary. |
| FMOD "Managing resources" and "Glossary" (HTML) | §2 | Not usable: both are 453-byte shells. The page content loads by script. |

Still missing, for the owner to fetch by hand if wanted:
- The two Polyphony slide decks: resolved in the third pass (§9). They give the method but no equations with values.
- The FMOD pages saved as "Web page, complete", or printed to PDF from a browser after the page has rendered. A shell copy contains no text.
- A transcript of the GDC talk is optional. The slides already cover the technical content.

## 9. Owner materials (third pass, 2026-12-08)

The owner supplied eight files from the fetch list in `local/research/spatial-audio/owner-2026-12-08b/` (machine-local, never committed). This doc keeps only summaries.

| File | Used for | Result |
|---|---|---|
| GDC 2024 GT7 sound slides (PDF) | §1 GT7, P5, P6, P7 | Text extracted. Gives the microphone set, the bus trial, the 3-step image-source recipe, the DFDN chain and its RT rule. No numeric values. |
| ASJ 2026 GT sound slides (PDF) | §1 GT7, P3, P5, P7 | Slide text is vector glyphs without a text layer. Pages rendered locally with the built-in Windows PDF API, nothing installed. Gives the camera-dependent EQ/IR stage at the end of the GTES chain, cabin IR by sweep or balloon, and the outdoor-convolution vs tunnel-DFDN split. |
| Schörkhuber et al., DAGA 2018, MagLS (PDF) | §4, P6 | Text read. Gives the cut-on: 1.5 kHz front, 2 kHz lateral, 2–4 kHz by signal. |
| DTIC ADA399561, Brungart & Rabinowitz (PDF) | §4.2, P6 | Text read. Gives the near-field ILD/ITD behaviour; replaces the [S2] JASA 1999 claim. |
| PCGamingWiki, Shift and Shift 2 (HTML) | §1 Shift | Read. FMOD 4.28 and 4.32 on the Madness Engine: [S2] becomes [S] for the middleware only. |
| Sennheiser Pro Talk, Chris Jojo (archived HTML) | §1 Codemasters, P1, P5 | Read in full. Gives Codemasters' cabin recording practice, the cabin IRs, the 7.1 fold-down and the target playback devices. |
| "Race car damage/reverb sound study" video (MP4, 256 s; possibly the Vimeo item) | none | Watched as frames, and the audio was measured per 2 s (level, bands, L/R correlation). It is a comparison reel of several games' damage and reverb sounds, with unknown capture chains. The game sections range from nearly mono (L/R correlation 0.99) to wide (0.1–0.2). Useful only for listening; no numbers carry over. |

Still missing after the third pass:
- GT7's actual values: the RT coefficient, the material filters, and the per-camera EQ and cabin IR curves. Neither deck gives them.
- Cockpit DSP specifics for Shift (FMOD is confirmed, the filter chain is not), Forza and Codemasters. No cabin filter values from any racing game.
- The GDC talk's audio examples. They could be heard but give no numbers.

### Sources that could not be reached or verified
- GTPlanet GT7 article (2026-09-25): HTTP 403 to fetch; resolved by the owner's copy (§8 table).
- All audiokinetic.com (Wwise) blog and doc pages: HTTP 403. Search snippets only, marked [S2].
- ASWG-R001: first pass used the Youlean summary; second pass uses the primary document from the owner (§5).
- SAE papers 2000-01-2728, 2002-01-1993, 2014-01-1974: paywalled; resolved by the owner's copies.
- FMOD docs on fmod.com load by script and fetch empty. Resolved in the second pass through FMOD's own CDN copy (§2).
- The FMOD 2.02/2.03 virtual-voices white paper is not on the CDN (404); the 2.01 version and Wayback copies exist.
- Project Acoustics en-us page redirected to an Xbox hub. The en-gb and de-DE learn.microsoft.com pages were cited.
- Resolved in the second pass: headphone EQ practice (§4.1), near-field (§4.2), LF crossover practice (§4: no renderer bypasses the HRTF), race-car cockpit levels (§6, broadband only), NFS Shift, LMU and DiRT Rally 2.0 (§1, descriptive only).
- Still not public:
  - race-car interior transmission per frequency band;
  - car-racing helmet insertion loss (motorcycle data used);
  - cockpit DSP parameters of any shipped racing game.
- Owner could fetch (paywalled, refused automated access, or text not extractable here):
  - resolved in the third pass (§9): PCGamingWiki Shift and Shift 2, DTIC ADA399561, MagLS (DAGA 2018), the archived Chris Jojo interview, and both Polyphony slide decks;
  - the Studio 397 sound-authoring guide as a PDF export, and its forum thread;
  - all audiokinetic.com pages: HTTP 403;
  - AES e-library papers 8322, 14762, 16768, 17042 (headphone EQ, near-field), and Heller et al., "Is my decoder Ambisonic?" (AES 2008);
  - JASA: Brungart & Rabinowitz 1999 (its content is now covered by the DTIC report), Kan, Jin & van Schaik 2009, Kulkarni et al. 1999, Zaunschirm et al. 2018, Kennedy et al. (doi 10.1121/1.3595512);
  - Kardous & Morata 2010 (Noise Control Eng. J.), the Młyński & Kozłowski 2009 full text, SAE 950045;
  - the White Rose (Leeds) motorcycle-helmet noise PDFs;
  - the [Shift 2-era Vimeo video](https://vimeo.com/26145971): the owner's video file may be this item, but its title does not say so.
