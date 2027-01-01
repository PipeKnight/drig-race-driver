# The original's films

The films in the install's `video/` folder and how the port plays them (backlog row 741). Tags as in the other documents: [D] read from the game's data, [V] read from the executable, [O] observed, AUTHORED for the port's own choices.

## 1. Files

Twelve Bink 1 films (`BIKi`), 29.97 pictures a second, sound at 48 kHz with the cosine transform [O]:

| File | Picture | Length | Sound | Played |
|---|---|---|---|---|
| `intro.bik`, `intro_us.bik` | 1280x720 | 68 s | one stereo track | at the start (`intro_video`) and after 30 s without input on the title screen (`attract_video`) |
| `GRID_career_intro_01.bik`, `..._us.bik` | 1280x720 | 28 s | one stereo track | before the first race of a career (`first_race_intro`) |
| `credits.bik` | 1280x720 | 165 s | one stereo track | after the career's final, and from the Extras menu (`credits`) |
| `driftbattle_e`, `driftfree_e`, `driftgp_e`, `nighttouge_e`, `protouge_e`, `stockcar_e` | 608x336 | 8 to 43 s | five mono tracks, one per language | before the first event of that discipline, and with Button 3 on the event's details |
| `lemans_e.bik` | 608x336 | 24 s | five mono tracks | inside the Le Mans entry page (`lemans_select`) |

## 2. Rules of the original

- The states `StateVideoPreStart` and `StateVideoPostStart` carry `filename`, `filename_us`, `skippable` and `volume` (0x57F880) [V]. `first_race_intro` is not skippable; the others are. `volume` is 0.75 for the credits and the discipline films, otherwise 1 [D].
- `filename_us` is used when the language is American English (id 0), else `filename` [V].
- A film's state stops the menu's song and sets the audio mix to Paused as it starts (0x57FA20), and undoes both as it ends (0x59B6A0) [O]. The port silences the garage and the song, which starts again from its beginning.
- Sound track by language (0x4E8A15): English 0, French 1, German 2, Italian 3, Spanish 4; any other language gets English [V].
- The title screen counts 30.0 s without input (0x508440), then goes to `attract_loop` [V].
- Discipline to film (0x5801E0): derby `Stock_Car`; drift battle `Drift_Battle`; drift grand prix and downhill drift `Drift_GP`; freestyle drift `Free_Drift`; `Midnight_Touge`; `Pro_Touge` [V]. Continue on an event's details plays it only while the profile has not marked it as seen (0x5798F0, 0x631610); the help button always plays it [V]. In a recording of the original the film comes after Enter on the details and before the choice of the car (`cp_video_drift_gp`, `cp_video_pro_touge`) [O].

## 3. The decoder

`grid_formats::bink` is a Rust port of FFmpeg's Bink demuxer, video and audio decoder (LGPL-2.1-or-later; `LICENSES/FFmpeg-Bink-LGPL-2.1-NOTICE.txt`). It reads versions f to k of Bink 1 and refuses anything else. A damaged packet is an error, never a crash. `grid-film-dump FILE.bik` (grid-probes) prints a film's facts and a checksum, or writes its pictures and sound for a comparison with FFmpeg.

Checked on 28 December 2026 against FFmpeg 6.1.1 with every film of the install: all pictures (16,062 in 12 files) are the same byte for byte, and all 40 sound tracks have the same number of samples with a greatest difference of 0.000013 of full scale. The library decodes the sound's loud passages above full scale (up to 1.10), as FFmpeg does; the game's limiter takes care of them.

## 4. The player

`crates/grid-app/src/film.rs`: a thread decodes 8 pictures ahead. The sound has its own thread, about three seconds ahead, and is a voice in the usual mix: it goes on while a frame takes long, as when a race loads under the film. The pictures follow the sound. On a computer that is too slow, pictures are left out and the sound goes on. The picture keeps its shape, with black at the sides.

- A key, a click, a touch or a pad button skips a skippable film. Function keys, Alt, Ctrl, Shift and the like do not. The screen under the film gets no input until the key is up again (AUTHORED).
- The Effects slider sets the films' loudness together with the film's own `volume` (AUTHORED).
- `[game] opening_film = off` leaves out the film at the start. Scripted runs (any `GRID_*` variable except `GRID_GAME_ROOT`, or window shots) play no films; `GRID_FILMS=on` or `off` decides for them.
- What the guide says as a page opens waits until the film over that page has ended; a film stops a line that still runs (AUTHORED).
- The first picture waits for the sound device, half a second at most (AUTHORED).
- A missing or damaged file is a warning in the log and the game goes on.

| Film | Where in the port |
|---|---|
| Opening | on the first loading screen, while the main menu loads (front_end_host.rs). Not with a quick start or `--menu` |
| Career introduction | on the loading screen of a career's first race; the race starts after the film |
| Credits | over the career screen when the International final is won |
| Discipline films | on an event's or offer's details: the first time the player goes on from there, and with Button 3 always. The page they lead to waits under the film; Back skips the film like any key (the original returns to the details). The career save keeps the seen ones (`film_seen NAME`) |

The port reads the English texts and voices only, so it plays `filename` and track 0.
