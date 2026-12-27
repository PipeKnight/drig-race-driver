# The project's own damage sounds

Sounds the original game does not have, for "Extra damage sounds" (`[sound] extra_damage`,
[docs/AUDIO_RESEARCH.md](../../../../docs/AUDIO_RESEARCH.md) §60). Until a file is here, an unused
sample from the player's own copy of the game plays in its place. No file of the game belongs in this folder.

| File | Plays | Without it |
| --- | --- | --- |
| `drag_plastic_loop.wav` | a plastic bumper, door or wing dragged over the road | `sp_sideroad` |
| `drag_metal_loop.wav` | a chrome bumper or an exhaust dragged over the road | `sp_sidemetal`, `dam_rimscrape` |
| `tyre_burst_1.wav`, `_2`, `_3` | a tyre that bursts; one is picked | `dam_tyreblow` |
| `tyre_flat_loop.wav` | a flat tyre that rolls, recorded as at 60 km/h | `dam_tyreflap` once a turn and `dam_rimroll` |
| `rim_scrape_loop.wav` | the rim of a flat tyre while its wheel slides | `dam_rimscrape` |
| `steam_loop.wav` | steam from a damaged engine | `dam_steam` |

Further takes have one more letter or digit: `drag_plastic_loop_b.wav`. Format: WAV, PCM, mono, 16 or
24 bits; loops repeat without a seam.

## To try files without building

`[diagnostics] extra_sounds = FOLDER` in `settings.ini` (or `GRID_EXTRA_SOUNDS=FOLDER`) plays the WAV files of a
folder in place of the ones built in.

## To add a file

1. Check its origin: an own recording or synthesis, CC0, CC BY, or a generator whose terms allow passing the
   file on in a GPL-3.0-or-later project. No NC or ND licence, nothing from other games, films or videos.
2. Put it here and in `FILES` of `crates/grid-app/src/own_sounds.rs`. It is then part of every build, Android included.
3. Add its row to the table below, its licence text to `LICENSES/` if it has one, and the author to the
   README's list of third-party work.

A test compares this folder, `FILES` and the table.

| File | Author | How it was made | Source | Licence |
| --- | --- | --- | --- | --- |
