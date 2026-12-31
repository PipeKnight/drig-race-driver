Fnew-light-shafts-and-tree-shadows-as-b773 Light shafts blend as in the original (2026-12-31, Claude Code, exterior-look; row 815).

Reference and method as in [F2115](F2115.md). The figures are display values of 255.

- **Row 815, light shafts.** Three causes, all in the shared shaft shader, so for every track:
  - Races blended in linear light. On the pixels where the two ways differ the error is 29.1 with
    the old way and 12.0 with display values.
  - The original's frame has 8 bits: each colour ends at one before the blend. A race track's sun
    goes up to 3, so its mist is white; ours was orange. On the pixels this changes at Haruna the
    error falls from 18.1 to 6.8.
  - The straight line that stands for the blend in a linear target went through 0.1 and 0.9 and
    was up to 17 too dark in between, seen in the second garage once its colour was right. It goes
    through 0.15 and 0.8 now. In the shafts of the second garage the brightness is 119.6,
    in the original 120.7 (before this change 126.1), and red over blue is 1.34 in both (1.39).
    At Haruna the percentiles of brightness stay within 1 of 255 over 92 pictures.
  - Washington, San Francisco, Milan, Okutama and Yokohama Docks were looked at while driving.
    San Francisco and Milan no longer turn white behind a shaft.
- **Density and tint for the enhanced look.** The owner likes the thick, warm rays San Francisco had
  before ("like smog"). A card can count as several layers of its haze and keep the warm hue above
  one ([LIGHT_SHAFTS.md](../docs/LIGHT_SHAFTS.md)). From pictures of the steps the owner chose on
  31 December 2026:
  - rays: density 0.25 is the default ("look ideal, we take it"), with a setting for the original and
    0.25, 0.5 and 1. They did not name a colour; the three have the warm tint their page opened with;
  - Haruna's mist and spray: a setting with the same values. They named no default; it is the original's.
- **Settings.** "Light shafts" and "Mist and spray" in PC Settings > Graphics (`[video] light_shafts`
  and `mist`, `--light-shafts` and `--mist`; [SETTINGS.md](../docs/SETTINGS.md)) change a running race
  of the Enhanced look at once. The Base look, phones and garages always have the original's; there
  the rows are greyed. Tests: the values are saved and read back, and reach the cards of a running race.
- **For the player notes:** two new settings, "Light shafts" and "Mist and spray". The sun's rays are
  lighter than in v0.1.5 by default, and Mount Haruna's mist is thin and grey as in the original
  instead of thick and orange; both can be made denser.
- **Measured before the choice:**
  - At density 1 San Francisco looks as thick as before. Milan then still burns out on 17 to 22 % of
    a picture (24 % before, 8 % at density 0, 11 to 13 % at 0.5).
  - Cost of density 1 with full tint at San Francisco: GPU at 1500 MHz 9.20 ms -0.02, four agreeing
    pairs; none on the CPU.
- **Haruna, the hill on the left:** the dark patches the owner saw there were dark ground between
  flat grey trees. With the trees' own light (previous entry) they are gone, and in a clip of
  three seconds the hill does not flicker.
- **Switches** (developer builds): `GRID_SHAFT_BLEND=linear` brings the old blend back;
  `GRID_SHAFT_DENSITY`, `GRID_MIST_DENSITY` and `GRID_SHAFT_TINT` set density and tint.
- **Checks** (Linux, together with the next commit): 241 tests of the touched modules and the 17 of
  them with game data pass, none failed; Clippy has no error.
