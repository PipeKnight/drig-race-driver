# Spatial audio realism: approaches in racing games and middleware
Purpose: collect what racing games, audio middleware and acoustics research do for in-cabin vs exterior listening, distance, HRTF and master-bus processing, and turn it into ranked, general proposals for DRIG on top of the original GRID baseline (AUDIO_RESEARCH §39/§40).

Marking used throughout:
- **[S]** the linked source states this (summarised in my own words).
- **[S2]** stated, but known only from a search snippet or a secondhand summary, because the page itself could not be fetched.
- **[I]** my inference or a proposed value. No source gives it directly.

Baseline from the original (AUDIO_RESEARCH §35, §39, §40, §43; observed in the original):
- **Cabin reverb.** While the audio camera is Internal, the game forces the EAX `InCar` preset on every frame: PreDelay 6 ms, Reflections −8.3 dB, late reverb −95 dB (effectively off), Decay 1.5 s, Damping 0.73, Treble −13 dB. The result is early reflections only, with the treble cut.
- **Zones.** The default reverb and the zone reverbs (Tunnel, BuiltUpTown, ...) switch instantly. Only the player car triggers them.
- **Routing.** Engine, exhaust, turbo, gearbox, crowd, ambience and AI go through `MainFilter`. Collision, wheel, skid and other mechanical sounds go through `InCarFilter` into the global reverb. Codriver, HUD and music stay dry.
- **No cabin filtering of the player engine.** The player engine has Treble 0 in every view: Bonnet, Internal and Chase.
- **Distance filtering.** Only AI engines get a distance low-pass, `ai_engine_treble_db`. Its lowest GAINHF is 0.053, which gives about −12 dB at 1 kHz and −31 dB at 10 kHz.
- **Positioning.** No OpenAL distance model and Doppler factor 0. The game computes gain and pitch itself, and sources are listener-relative.
- **What this means [I].** The original already has a cabin cue (a short reflection layer with the highs cut) and a distance tone cue for AI. It has no transmission loss for the player car's own exterior sources, no diffuseness change, no limiter and no voice culling beyond its own gain curve.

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
- **[S2]** GT7 records separate targets (intake, engine bay, interior, exhaust) and places them in the surround field according to the camera view. For each car, a cabin impulse response is recorded and the player car is convolved with it in the interior view. Source: [GTPlanet 2026-09-25, 403 to fetch](https://www.gtplanet.net/polyphony-digital-explains-how-gran-turismo-7-engine-sounds-work-reveals-lotus-evora-and-amg-one-20260925/).
- **[S2]** A GDC 2024 talk (Kimura, Takeuchi, Minagawa) covers impulse responses and an early/late reverb split. Source: [GDC Vault, GT7 sound](https://gdcvault.com/play/1034189/-Gran-Turismo-7-Sound).
- **[S]** GT7 renders to 360-degree virtual speakers with third-order Ambisonics on PS5. Source: [PlayStation editorial](https://www.playstation.com/en-gb/editorial/how-gran-turismo-7-harnesses-the-power-of-ps5/).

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

### Codemasters (GRID lineage, F1, DiRT)
- **[S]** F1 22 used isolated tracks of intake, exhaust, turbo, transmission and cabin recorded at race events. Source: [Yahoo, F1 2022 audio](https://news.yahoo.com/f1-2022-uses-real-formula-one-race-day-audio-102534651.html).
- **[S]** DiRT Rally used interior microphones. Source: [Red Bull interview](https://www.redbull.com/ke-en/dirt-rally-interview-making-the-best-rally-sim).
- **[S]** GRID (2008) used Ambisonics on PS3/360. Source: [Wikipedia](https://en.wikipedia.org/wiki/Race_Driver:_Grid).
- **[I]** The PC build we reference uses EAX/OpenAL and does not do that.

### Others
- **[S]** MSFS 2024 recommends recording interior and exterior at the same time, and building a cockpit impulse response from a sweep played through a loudspeaker. Source: [MSFS 2024 SDK, recording audio](https://docs.flightsimulator.com/msfs2024/retail/sound/aircraft-audio/recording-audio/).
- **[S]** Arma Reforger has a vehicle "coverage" variable (0..1) that drives how muffled the outside is from inside a vehicle. Source: [Arma Reforger: Audio occlusion](https://community.bistudio.com/wiki/Arma_Reforger:Audio:_Occlusion).
- **[S]** BeamNG users report voice-budget problems when 8+ cars run full audio. Source: [BeamNG forum](https://www.beamng.com/goto/post?id=1019163).
- No usable technical source was found for NFS Shift.

**Summary [I].** Every modern sim separates interior and exterior. They do it with separate recordings (Forza, GT7, rF2, Codemasters) or with filtering and convolution (GT7, Project CARS, rF2 cockpit filtering). GRID's PC content is mostly single-perspective samples, so DRIG must produce the cabin difference with DSP. That is the GT7/Project CARS route, without the per-car recordings.

---

## 2. Middleware: what they offer and what DRIG can reimplement

| Feature | Who | What the source says | Reimplementable in DRIG [I] |
|---|---|---|---|
| Obstruction / occlusion | Wwise, FMOD, CryEngine | **[S]** Obstruction affects the dry path only; occlusion affects dry and wet. Both drive volume and low-pass curves. [CryEngine Wwise doc](https://www.cryengine.com/docs/static/engines/cryengine-5/categories/23756816/pages/44964998), [CryEngine FMOD doc](https://www.cryengine.com/docs/static/engines/cryengine-5/categories/23756816/pages/44964950), [FMOD set3DOcclusion](https://bobthenameless.github.io/fmod-studio-docs/generated/FMOD_Channel_Set3DOcclusion.html) | Yes. A scalar 0..1 "cabin coverage" per voice, mapped to gain plus a filter. Cheap. |
| Transmission loss | Wwise Spatial Audio | **[S2]** TL 0..1 per surface or room; the maximum across crossed surfaces is used (2023.1). Portals give diffraction. [TL in Unreal](https://www.audiokinetic.com/en/blog/transmission-loss-practical-application-in-unreal/), [rooms and portals](https://audiokinetic.com/en/blog/rooms-and-portals-with-wwise-spatial-audio) (403) | Yes, for the cabin as a "room": exterior sources get the cabin TL when the listener is inside. |
| Virtual voices | Wwise, FMOD | **[S]** FMOD audibility combines distance, volume, priority and occlusion. Priority overrides audibility. The quietest voices are stolen first. A voice whose volume falls below a threshold (about 0.001) turns virtual. [FMOD resources](https://fmod.com/docs/2.03/api/managing-resources-in-the-core-api.html), [FMOD virtual voices](https://documentation.help/fmod-studio-api/virtualvoices.html). **[S2]** Wwise: "below threshold", max instances, "kill if finite else virtual". [Wwise voices](https://www.audiokinetic.com/en/how-to-get-a-hold-on-your-voices-optimizing-for-cpu-part-1) | Yes. Rank voices by audibility, render the top N, keep the rest advancing silently and fade them back in. |
| Air absorption | Steam Audio (Apache 2.0) | **[S]** Three bands (0–800, 800–8000, 8000–22000 Hz). Gain = exp(−coef·d), with default coefficients 0.0002, 0.0017, 0.0182 per m. [air_absorption.cpp](https://github.com/ValveSoftware/steam-audio/blob/master/core/src/core/air_absorption.cpp), [bands.cpp](https://github.com/ValveSoftware/steam-audio/blob/master/core/src/core/bands.cpp), [direct effect](https://valvesoftware.github.io/steam-audio/doc/capi/direct-effect.html) | Yes, directly (formula and constants; Apache 2.0). |
| HRTF interpolation, spatial blend | Steam Audio | **[S]** Nearest or bilinear HRTF interpolation. A "spatial blend" fades toward a flat HRTF. Overlap-add convolution with a Tukey window over 1.25× the frame size; no explicit HRTF crossfade. [binaural_effect.cpp](https://github.com/ValveSoftware/steam-audio/blob/master/core/src/core/binaural_effect.cpp), [overlap_add_convolution_effect.cpp](https://github.com/ValveSoftware/steam-audio/blob/master/core/src/core/overlap_add_convolution_effect.cpp) | Yes. "Spatial blend" is exactly the knob for in-cabin diffuseness. |
| Occlusion / reflections / directivity | Resonance Audio | **[S]** Occlusion cuts the highs more than the lows. Separate spatialised early reflections and a late reverb. Source directivity (alpha, sharpness). [Resonance concepts](https://resonance-audio.github.io/resonance-audio/discover/concepts.html) | Directivity is a good fit for exhaust vs intake (rear vs front lobe). |
| Designer multipliers | Project Acoustics | **[S]** Occlusion multiplier, wetness adjustment in dB, decay time multiplier, outdoorness (−1..+1). [What is Project Acoustics](https://learn.microsoft.com/en-gb/gaming/acoustics/what-is-acoustics), [Unreal/Wwise design tutorial](https://learn.microsoft.com/de-DE/gaming/acoustics/unreal-wwise-design) | The pattern fits: expose a few global multipliers in `[sound]` settings rather than per-track data. |
| Attenuation settings | Unreal | **[S]** Air absorption as LPF/HPF interpolated over a distance range. Non-spatialised radius (the source bleeds to 2D near the listener). Focus azimuth with distance, priority and volume scales. Occlusion LPF with an interpolation time. Priority attenuation by distance. Reverb send by distance. [Unreal sound attenuation](https://dev.epicgames.com/documentation/en-us/unreal-engine/sound-attenuation-in-unreal-engine) | Yes. "Non-spatialised radius" is a ready-made model for the cabin: sources close to the listener become partly 2D. |
| Doppler | Unreal, practice | **[S]** Unreal's Doppler node has an intensity and a smoothing interpolation speed ([API](https://dev.epicgames.com/documentation/unreal-engine/API/Runtime/Engine/USoundNodeDoppler)). Developers report a tuned mapping sounds better than the raw formula ([Unreal forum](https://forums.unrealengine.com/t/audio-engine-thread/87288/24)). Roblox needed scale ×6 for a convincing fly-by ([devforum](https://devforum.roblox.com/t/realistic-doppler-effect-aeronautica/3171754)). | The original computes pitch itself (§32). Any Doppler must layer on top, smoothed and clamped. |
| Master mixing | Wwise HDR, Mastering Suite, Frostbite | **[S]** DICE HDR audio is numerically equivalent to limiting on loudness values; sounds are prioritised rather than competing. Frostbite's master unit has a high-pass, shelves, a compressor and a clipper, with presets for home cinema / hi-fi / TV. [Frostbite HDR](https://ea.com/frostbite/news/how-hdr-audio-makes-battlefield-bad-company-go-boom), [Adaptive mixing in Frostbite](https://www.slideshare.net/slideshow/adaptive-mixing-in-frostbite/3128152); **[S2]** [Wwise HDR](https://www.audiokinetic.com/en/blog/wwise-hdr-overview-and-best-practices-for-game-mixing), [Mastering Suite](https://www.audiokinetic.com/en/blog/the-story-behind-the-mastering-suite) | Yes. A small master chain plus an output preset (speakers / headphones / phone). |
| Envelopment / source size | FMOD spatializer | **[S]** "Envelopment", sound size and min extent widen a source until it surrounds the listener. [FMOD glossary](https://www.fmod.com/docs/studio/glossary.html) | Yes. Extent maps onto the existing pairwise pan as a spread width. |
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
  - **No source gave a crossover number.**
  - **[I]** Try 150–250 Hz: below it, send mono to both ears with only the ITD, without the band and notch filters. This also removes comb colouring at the bottom, where DRIG's 24-virtual-speaker sum is most audible as rumble.
- **[S] Externalisation.** Early reflections roughly 20–80 ms after the direct sound help sounds appear outside the head, the contralateral ear most. Spectral detail matters in the direct path but much less in the reverberant part. Sources: [DAGA 2019](https://pub.dega-akustik.de/DAGA_2019/data/articles/000396.pdf); [Applied Sciences 2019](https://www.mdpi.com/2076-3417/9/3/460); [Meta Reality Labs, room divergence pilot](https://research.facebook.com/file/1268695427274070/Towards-determining-thresholds-for-room-divergence--A-pilot-study-on-perceived-externalization.pdf); [PMC review](https://pmc.ncbi.nlm.nih.gov/articles/PMC3846779).
- **[S] Steam Audio** offers SphereITD/full-phase options and a "spatial blend" toward a flat response (§2). The blend is the mechanism for in-cabin diffuseness.
- **Not found:** a public source with headphone EQ targets for game binaural, or with near-field HRTF practice in racing games.

---

## 5. Master bus

- **[S] Loudness targets.** ASWG-R001 (secondhand summary): home consoles/PC about −24 LKFS ±2, portable about −18 LKFS ±2, true peak ≤ −1 dBTP ([Youlean summary](https://youlean.co/?p=26839)). EBU R128 uses −1 dBTP as the maximum true peak ([EBU R128](https://tech.ebu.ch/docs/r/r128-2014.pdf)). Measurement is per ITU-R BS.1770 ([BS.1770-5](https://www.itu.int/dms_pubrec/itu-r/rec/bs/R-REC-BS.1770-5-202311-I!!PDF-E.pdf)).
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
- **[S] Glass.**
  - Laminated side glass gives 2–6 dB less than tempered glass in the 2–6 kHz band, and glazing work focuses on 2–6 kHz ([SAE 2000-01-2728](https://saemobilus.sae.org/content/2000-01-2728), abstract only).
  - One patent's target transmission loss rises about 9 dB/octave from 800 to 2000 Hz, then about 3 dB/octave ([US5478615](https://patentimages.storage.googleapis.com/9a/90/e6/5ddced2c0b47ba/US5478615.pdf)).
- **[S] Tyre and wind.**
  - Tyre/road noise peaks around 1 kHz ([Tire Technology International](https://www.tiretechnologyinternational.com/features/case-study-passenger-comfort-and-road-surface-noise-analysis.html)).
  - Tyre and aero noise overlap at roughly 350–900 Hz, and aero dominates above roughly 100–130 km/h ([NATO STO EN-AVT-287](https://www.sto.nato.int/publications/STO%20Educational%20Notes/STO-EN-AVT-287/EN-AVT-287-11.pdf); [arXiv 2207.02120](https://arxiv.org/pdf/2207.02120)).
- **[S] Cabin room acoustics.**
  - A typical cabin is about 3.35 m³, with the first modes near 111 and 130 Hz ([COMSOL car cabin model](https://doc.comsol.com/6.1/doc/com.comsol.help.models.aco.car_cabin_acoustics/car_cabin_acoustics.html)).
  - Classic T60 is often not valid in cabins because energy decays very fast ([Archives of Acoustics](https://acoustics.ippt.pan.pl/index.php/aa/article/view/4290)).
  - "Booming" is a 20–300 Hz complaint (SAE 2014-01-1974, abstract).
- **[I] What this implies.**
  - The cabin is not a reverb room. It is a short, dense, damped set of early reflections (which the original's InCar preset already approximates) plus a low-frequency modal boost around 100–130 Hz.
  - Exterior sources reach the ear through a low-pass-like transmission curve: flat to about 400 Hz, then −25 to −35 dB by 2–4 kHz.
  - Race cars (thin panels, no insulation, often polycarbonate windows) would sit at the lighter end of this range, roughly half the dB of a road car. That is an inference; no race-car interior data was found.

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
- **Loudness:** pre-limiter gain staging toward about −24 LUFS integrated for desktop and −18 LUFS for the phone build [S2 targets]. The limiter is a safety net and should not be working constantly [I]. Add a debug meter (momentary and short-term LUFS, gain reduction) to the audio diagnostics so it can be checked.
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
- **Per-group offsets [I]:**
  - exhaust: full curve, since it is far behind the cabin;
  - engine/intake: curve minus 3 dB of loss in the low-mid band, plus a structure-borne low boost of +2–3 dB at 60–200 Hz, because the firewall passes lows;
  - tyres: curve, keeping 1 kHz no more than −6 dB so grip stays readable (the Project CARS lesson [S]);
  - wind: above about 100 km/h, a rising roof/pillar noise layer, if a wind sample exists.
- **Interaction with the original:** these sounds currently go through `MainFilter` with Treble 0, so the original applies nothing here. The transmission filter is new realism on top.
  - The mechanical sounds already on `InCarFilter` keep the original routing.
  - Expose `[sound] cabin_filter = original | realistic`. With `original`, coverage has no effect.

### P4. In-cabin diffuseness: direction less sharp (owner request)
- **Speaker pan:** at coverage c, blend each voice's pairwise pan toward a diffuse spread. For example, extent = 30° + c·150° [I], so the source smears across neighbouring speakers, or mix (c × 0.6) of the voice into all speakers at equal power [I]. Keep a residual direction (c·0.6 rather than 1.0) so a car alongside is still placed left or right.
- **Binaural:** use Steam Audio's "spatial blend" toward a flat HRTF [S mechanism], with blend = c × 0.5 [I]. Also reduce ITD and ILD by the same factor, so cabin sources sit nearer to the head.
- **Exterior views (chase, TV):** coverage 0 and full directional rendering. The fade spread drops to the FMOD-style minimum extent, which keeps nearby sources from collapsing to a point [S mechanism].
- **Low frequencies:** below the crossover in P6, always mono or near-mono in every view. Lows are hard to localise [S FH5], and this keeps the bass solid.

### P5. Cabin early-reflection and modal layer, extending the original InCar
- **Keep the original's InCar preset** (PreDelay 6 ms, Reflections −8.3 dB, late reverb off, Treble −13 dB) exactly as the baseline [O]. It already gives most of the "small room" cue.
- **Add [I]:**
  - feed the cabin reverb send from the exterior voices with gain c × (−12 dB), so the engine also excites the cabin reflections, as in FH5's cabin IR from all directions [S];
  - 4–6 taps at 1.5–6 ms (cabin dimensions 0.5–2 m), spread across speakers or binaural directions for envelopment;
  - a small low-frequency resonance: a peaking EQ of +3 dB, Q 2 at about 120 Hz on the cabin path, which stands in for the cabin modes [S data 111–130 Hz];
  - no long tail, since cabin T60 is very short [S].
- **Option for later:** a generic convolution cabin impulse response. Not per car, because GRID has no recordings.

### P6. Binaural quality fixes (HRTF mode)
- **Low-frequency bypass [I, no number in sources]:** Linkwitz–Riley crossover at about 200 Hz. Below it, mono to both ears with the ITD only. Above it, the existing 24-speaker HRTF. This removes comb colouring and rumble below 200 Hz.
- **ITD interpolation:** per-sample fractional-delay interpolation, never jumps [S MATS 5–9 µs]. Spectral band gains crossfade linearly over one block (≤ 10 ms) [S equivalence of output crossfade and filter interpolation; I duration].
- **Externalisation in exterior views:**
  - a light early-reflection set at 20–60 ms, −15 to −20 dB, slightly decorrelated per ear, stronger toward the far (contralateral) ear [S range, I levels];
  - this is the "light room reflection" the owner mentioned;
  - fade it out as cabin coverage rises; P5 takes over there.
- **Headphone EQ:** no game source found. Keep it flat; leave as a user option later.

### P7. Reverb zone crossfade (optional realism over the original)
- **[O]** The original switches zone presets instantly.
- **[I]** Option: crossfade between the old and new reverb parameter sets over 300–500 ms, or run two reverb instances and crossfade their outputs. Default stays `original` (instant), so the reference A/B keeps the original's sound.

### Validation plan [I]
- **Fixtures:** for each proposal, record matched clips per camera (chase vs cockpit) on 3 representative tracks: a street circuit with buildings, an open circuit, and one with a tunnel. Use 3 cars: a road car, a GT and an open-wheel or prototype.
- **Measure:** true-peak maximum, integrated LUFS, gain reduction share, the level of the farthest audible opponent at 300/500/1000 m, and the interior/exterior spectral difference per octave.
- **Report:** numbers, not only impressions, alongside the owner's listening notes.

---

### Sources that could not be reached or verified
- GTPlanet GT7 article (2026-09-25): HTTP 403. Only search snippets were used, marked [S2].
- All audiokinetic.com (Wwise) blog and doc pages: HTTP 403. Search snippets only, marked [S2].
- ASWG-R001 primary document: not found. The Youlean summary was used.
- SAE papers 2000-01-2728, 2002-01-1993, 2014-01-1974: paywalled, abstracts only.
- FMOD Studio docs page fetch was empty. Search snippets and an older mirror were used.
- Project Acoustics en-us page redirected to an Xbox hub. The en-gb and de-DE learn.microsoft.com pages were cited.
- No source found for:
  - an HRTF low-frequency crossover value;
  - headphone EQ practice in games;
  - race-car (as opposed to road-car) interior transmission data;
  - NFS Shift, LMU or DiRT Rally 2.0 cockpit DSP specifics.
