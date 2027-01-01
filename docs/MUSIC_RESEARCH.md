# The original's music: files, rules and the port

31 October 2026, Claude Code (car-series; the owner asked for the music research part first, sized,
with no port yet). Static analysis of `local/compatibility/grid-unpacked.exe` (cache `local/re-cache`)
and of the purchased `audio/Music/*.WIM` and `audio/CMSamples.dic`. A subagent surveyed the code. I
re-checked the codec table and the channel layout myself. GRID was not launched, and no decoded audio
was kept.

30 December 2026: sections 3 to 7 written again with the port. Section 4 answers which races have music.

Labels: **[O]** read in code or data; **[I]** interpretation.

This corrects docs/AUDIO_RESEARCH.md §28, which had the WIM data as an unknown compressed codec and
`raceend.WIM` as the race-end music.

## 1. The WIM format: 8-channel μ-law

- **[O]** 0x43EC80 (`cmr6_audio_manager.cpp`) sets up stream bank 0:
  - width 1 byte, interleave 8;
  - rate field 0x107D00: 32000 plus bit 0x100000, which is the dic "looped" flag 0x10 [I: looped];
  - format 0x2001, buffer 0x180000.
- **[O]** The platform check 0xA2D330 allows interleaved streams only as mono PCM (0x1101) or
  μ-law (0x2001). For 0x2001 it sets the "compression factor" to 2.0. The validator 0xA22480
  takes up to 8 channels and sizes the buffer from rate·interleave·2/factor.
- **[O]** The decoder 0xA27A20 (UpdateInterleave) is sample-interleaved with an 8-byte stride and
  no block or channel headers. Each byte goes through the 256-entry int16 table at 0xE50938.
  - That table is G.711 μ-law. I re-checked all 256 entries [O].
  - The exe has no IMA or MS ADPCM step table.
  - Each channel feeds its own mono OpenAL source.
- **[O data]** The files hold whole frames:
  - 28,311,552 bytes = 110.6 s (music01, 02, 06, 07, 08, replay1);
  - 31,457,280 bytes = 122.9 s (music03, 04, 05, raceend, replay2).
- **[O data]** music01 decodes smoothly, from 30 s in. Lag-1 autocorrelation:
  - channels 0–6: 0.97–0.98 (RMS 3000–7500);
  - channel 7: −0.19 (RMS 1640), a high-frequency layer [I: percussion].
- **[I]** The extension letter names the codec: WIP is PCM, WIM is μ-law, WIO is Ogg and WIA is
  ADPCM.

## 2. Stems [O data, I roles]

- **Race tracks** (music01, music03; correlations 30–40 s): channel 0 correlates with 4, and 1
  with 5, at 0.5–0.8. Channels 2, 3, 6 and 7 are independent. So they are stems, not stereo pairs.
- **replay1:** four independent stereo pairs, (0,1) (2,3) (4,5) (6,7). That is four songs, one
  per pair.
- **raceend:** one stereo song repeated on all 8 channels, with silence at the start and the end.

## 3. The music manager (`cmr6_audio_music_manager`) [O unless marked]

The manager sits at audio object +0x24920; offsets below are its own. This section was read again in
full on 30 December 2026. Three points of the October version were wrong: the signal for key events
exists (§4), the default mode is not silent, and `+0x60`, `+0x5C` and `+0x68` are now named.

- **Start of the race song (0x4414E0, 0x42A9C0).** The player's speed, averaged over 5 samples taken
  every 0.033 s, reaches 5 mph. Then the chooser 0x4127C0 names the file; 15 updates later the master
  voice and 7 substream voices (index << 8) start at −96 dB. Le Mans music and replays do not wait.
- **Restart of the race (0x454870).** The song stops and starts again from its beginning at 5 mph; the
  chooser does not run again (+0x120 stays set). After a replay it does (0x420D20).
- **Group [I].** The race's and the replay's voices use the group pointer at +0x5D4, Race Music (10).
  The menu's voice uses +0x5F4, Music (18). Both carry the Music Volume trim (docs/PAUSE_MENU.md).
  Ducking is the mix modes' work: Talking while the engineer speaks, Paused −48 dB, and so on.
- **Positions (constructor 0x4208A0; race).** Channels 0 and 1 are left (x −1), 4 and 5 right (x 1),
  2 and 3 in the middle, 6 at x −0.25 and 7 at +0.25. In a replay (0x434860) and at the end of Le Mans
  (0x4349E0) even channels are left and odd ones right.
- **Levels of the race song (0x4414E0, each update, dB, clamped to [−48, 0]):**

  | Channels | Rule |
  |---|---|
  | 1 and 5 | the ordinary pair |
  | 0 and 4 | the last lap's pair: laps completed + 1 = laps of the race (+0x60). The pairs change over in 40 updates (+0x64, 0.025 each) |
  | 2 | the base, always 0 dB |
  | 3 | speed: 0 at 80 mph to 1 at 150 mph as an amplitude, at most −2 dB |
  | 6 | place: −12 dB for each place behind the first and up to −2 dB below full speed; silent from 4th |
  | 7 | only in the lead: the speed level + 4 dB, at most 0 |

  - *Rolling:* every channel but 2 also gets the average speed / 50 mph as an amplitude.
  - *Crash:* a drop of more than 300 mph per second against any of the 5 samples sets the timer +0x68
    to 0. It stays 0 until the car does 30 mph more than three quarters of the speed at the crash;
    that mark falls by 0.1 mph an update. The duck is 48 − 15·seconds dB.
  - *A long lead:* after 25 s in one place at the front (+0x5C, back to 0 with every change of place)
    the song falls by 1 dB of duck a second, at most 36 dB. On the last lap the timer shrinks by 2 %
    an update, so the song comes back.
  - Both ducks count by a quarter on the pairs, by a sixteenth on channel 2, by half on 3, 6 and 7.
  - A replay or flashback (`[+0xC]+0x24`) clears both.
- **Replay music (0x420CC0).** 0x434440 starts it when `StatePostRace` has been entered (flag +0x34DA5
  of the audio object, set at 0x583B00) and the race's byte +0x11 is set [I: the race is over]. So it
  belongs to the whole time after a race, results included, and **not** to an instant replay from the
  pause menu. With song n it plays `replay((n − 1)/4 + 1)`, pair (n & 3)·2 at 0 dB. It is not started in
  mode Off. `StateAudioStopReplayMusic` (0x579240) stops it 0.5 s after the way out begins.
- **`raceend.WIM`** starts only through `startLemansMusic` (0x420D90), called by 0x434440 when the race
  is the 24 Hours of Le Mans, longer than 120 s, and no more than 120 real seconds are left. It plays
  the pair 0/1 at any speed.

## 4. Which races have music [O code and data]

- **The option (`race_music_option`, 0x4A9E80, 0x47B040).** Registered as 1 (`push 1` at 0x4AC7AF); a
  profile of the finished game stores 1. No page can change it: the Sound Setup of every flow has the
  item `music_toggle` and the language files have its texts in every language ("Race Music": Off, Key
  Events Only, On), but the item is written with `IBVisibilityControl visible=false`.
  - 0, Off (0x420DF0): nothing in the race and nothing after it.
  - 1, Key Events Only (0x420E40): music in a race that names its song.
  - 2, On (0x412980): a random one of the eight songs in every race.
- **The signal for a key event.** Every update 0x434440 asks the game mode (virtual +0x9C) for a song
  number, unless the mode is On. With an answer other than −1 it sets +0x13C and +0x121, takes the
  number as the song, and the music plays in mode 1. All modes but the career answer −1 (0x4C1DF0).
  The career's answer is 0x6766B0, in this order:
  1. **The race whose pay founds the own team** (0x637330): no team yet, the event's last race, and bank
     + pay so far + `per_race_wage` + `objective_money_bonus` reach `start_race_team`. The song is
     `career_global_settings.start_team_audio_index_id`.
  2. **Every race of a head-to-head** (0x637930): `event.audio_index_id`.
  3. **A race whose win earns the next licence** (0x675F40): no international licence yet, the event's
     last race, and the reputation for winning it, with the assists' bonus, reaches the region's next
     rank. The song is the `license_audio` row of that rank and region; the international licence has
     one row for all regions.
- **The songs** (`audio_index`; the number is the one in the file name):

  | No. | Name in the database | Played for |
  |---|---|---|
  | 1 | Atomsplitter | international licence; the international head-to-head |
  | 2 | RazorsEdge | pro licence, United States; its rookie head-to-head |
  | 3 | XLR8 | founding the team; the expert head-to-heads of all three regions |
  | 4 | Gridlock | expert licence, Europe; its pro head-to-head |
  | 5 | Bladehead | expert licence, Japan; its pro head-to-head |
  | 6 | Burnbaby | expert licence, United States; its pro head-to-head |
  | 7 | Vroom | pro licence, Japan; its rookie head-to-head |
  | 8 | Infection | pro licence, Europe; its rookie head-to-head |

- So a Race Day race, an online race, a test drive and most career races of the finished game have no
  music while driving. `local/` recordings of a Race Day race with Music Volume 100 agree: see §7.

## 5. The menus [O]

- One of `femusic`, `femusic1` and `femusic2` (`.WIO`, Ogg Vorbis, stereo, 32 kHz, looped) plays on the
  Music group from the front end's start (0x4412A0). Each file holds the song (192, 142 and 169 s) and
  seven fillers of 0.85 s; only sample 0 is used.
- 0x420AB0 chooses by the garage [I: the level of the garage ambience, §56 of AUDIO_RESEARCH]: 3 gives
  `femusic1`, 4 and 5 give `femusic2`, everything else and the online lobby `femusic`.
- 0x44AD80 fades it in over 2.5 s and out over 3 s, a straight line of 24 dB. Films stop it (0x57FA20,
  0x53A600) and it starts again after them (0x59B6A0, 0x53A840).
- `femusic3.WIO` (294 s) is installed and not in `CMSamples.dic`: nothing can play it.
- `gar_level*.WIA` are garage ambience, not music (AUDIO_RESEARCH §56).

## 6. The port

- `grid_tools::music`: files and mu-law, the layers, which music plays when (`Director`), the stereo
  player with a 32 to 48 kHz filter, the menu's song and its fade. `grid_tools::career::music`: the key
  races, by playing the career's own reward rules on a copy with the last race won.
- `grid-app` `music_sound.rs`: one voice in a race and one in the menus. A song is read from the
  installation when it starts (28 to 31 MB) and dropped when it ends. Nothing is copied or stored.
- `[sound] race_music = off | key_events | on`: the original's switch, visible in the Sound Setup and in
  PC Settings > Audio, with the original's texts. `[game] race_song` carries the career's song.
- An installation without the songs, as a phone's: no voice starts and nothing is read. The race menu's Sound Setup
  has no Race Music row; PC Settings greys it, and Music Volume too when the menu's songs are also missing, and says why.
- Differences [AUTHORED]: gains move over 10 ms instead of in steps; the pause holds the layers.
- Not ported: the online lobby's rule. While a film plays in the garage the song is silent, and it starts again from its beginning with its fade after it.

## 7. Evidence and what is open

- **Race Day races have no song while driving [O recordings].** Six recordings of the original (Race Day, Music Volume 100 in at least one of them, 61 to 149 s) were
  searched for the base layer of all eight songs: likeness 0.024 to 0.035 everywhere, and no song stands out. The same search finds a song mixed into one of these
  recordings at equal loudness (0.11, 5 times the next song), 6 dB (0.07, 3 times) and 12 dB (0.04, 1.8 times) below the race; at 18 dB it does not. So a song
  that a player could hear beside the cars was not there, as section 4 says.
- **The rules, proven on the running original [O, 31 December 2026].** Six career runs driven by the game's own computer driver, effects and speech at 0,
  music at 10; the sound of the game's process and, 20 times a second, the manager's own state.
  - *Which race.* An ordinary race with the option On had a random song (1). In the default mode a head-to-head had song 8 with the key flag set. An event of
    two races with the reputation 500 short of Europe's Pro licence: its first race was silent, its last one had song 8, the `license_audio` row of that
    licence. The race whose pay founds the own team had song 3 with the
    flag set, the driver offer's race before it none. The replay after a race with a song used its number, the one after a silent race a random one (3 and 8 in two runs).
  - *Levels.* The table of section 3 gives all eight levels of the game's state within 0.5 dB in 14,118 states, except channel 3 (90 % within 0.5 dB;
    it follows the speed of the moment, and the logged speed is up to 0.03 s old). A crash, the last lap's change of pairs and every place from 17th to
    the lead are in them. So is a lead of 110 s: the pair falls to −9 dB and the bass to −2.2 dB as the rule says, and the last lap brings them back.
  - *Files.* The layers of the named file, fitted to the recording, leave 9 to 25 dB less than the sound, at the levels the state names. After the crash the
    sound falls and returns as the rule says.
  - *Loudness and places.* A channel at 0 dB plays 4.5 dB below full scale at Music Volume 10: 0 and 1 only on the left, 4 and 5 only on the right, 2 and 3
    with 3 dB less on both sides, 6 (x −0.25) 4 dB louder on the left. The replay's pair is hard left and right at the same loudness.
    So the device spreads a voice at equal power over ±45 degrees and gives one side everything beyond. The port does that for the music; its other sounds use
    a softer law (row 1006). −4.5 dB is the PC table's master −3, platform −1 and camera −0.5.
  - *Times.* The race song starts at 12 to 15 mph (5 mph and the 15 updates), the replay song 0.3 to 0.4 s after the race's end, under the statistics
    page. It plays on through the staged results, the replay and the results, and stops with the loading page after them.
  - *Menus.* `femusic` plays from its beginning when the main menu opens and again when the menus return after a race, 6.5 dB below full scale: the PC table's
    master −3, platform −1 and camera −2.5, each side of the file on its own speaker.
    *Speech.* All of it was recorded with the Speech Volume at 0. In the 315 seconds of three races that the fit explains, the song never drops by the
    Talking mode's 9 dB. That lines were due there is likely but not proven, and the code shows no condition for it [I]. The port ducks nothing at Speech Volume 0.
    The third garage plays `femusic2`, and the garage after the season that brought the Pro licence `femusic1`, as the rule says.
