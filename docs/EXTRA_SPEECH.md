# Engineer lines the original never plays

27 December 2026, Claude Code (audio-prop-sounds). Backlog row 829. Which recorded lines have no use in
the original, what they say, and where each one plays with "Extra content" on ([SETTINGS.md](SETTINGS.md),
`[game] extra_content = on`), the default on computers. With "Original game" or "Packs only" nothing here runs. The rule engine is described in
[SPEECH_AUDIO_RESEARCH.md](SPEECH_AUDIO_RESEARCH.md), the search in [CUT_CONTENT.md](CUT_CONTENT.md) section 5.1.
[D] from the shipped data, [V] read in the code, [R] by a speech recogniser, [I] inferred.

## 1. What the lines say

All 1,800 English lines outside the names folders were transcribed with Whisper large-v3 (faster-whisper 1.2.1,
32 kHz lines resampled to 16 kHz) [R]. The Windows recogniser used before failed on every line with the radio
effect; this one reads them. The transcripts stay out of the repository. Names it misspells were matched with the
`driver` and `team` tables.

Findings about the original:
- **The derby's barrier lines name the wrong driver** [D, R]. The lines `AI1HitBarrier_n` count from another first
  driver than `DDAnTerminal`, but the event file pairs both with the same driver ids. Ten of the eleven
  barrier messages name somebody else, and so does the wreck message for Gary Buckley (id 564). It is hard to
  notice, because each message also asks that the driver sits in one fixed race entry.
- `carDamLossRightWing` is recorded, but the message for the right wing plays the rear wing's line [D].
- `pos4thGap3` (three seconds behind third) is recorded, but its message plays the two-second line [D].
- `ddEliminated` looks for its files in `11_endofrace`; they lie in `14_dderby` [D].
- `team2BlownEng_1` is missing, so this team mate's blown engine is silent; takes 2 and 3 exist [D].
- One driver offer asks for `driverofferintro_21d`, a name that does not exist (take 21 does), and three for
  `driverofferintro_42`, a file without a definition [D].
- **Driver offers have introductions of their own.** The original speaks an offer's `race_intro_speech`
  (0x4CF680) over the grid intro (0x59E302) and the staged intro (0x5A23F9) in place of the general line;
  45 of 76 offers have one [V, D]. The port read only the general lines. This belongs to the normal game and is
  done there: `[game] speech_offer_intro`, `race_audio.rs`. The staged intro also has `DriverOfferTopSpeed` and
  `DriverOfferFastLap` for the two test objectives (0x4CF740 gives 5 and 6) [V]; the port's test drives have no
  intro to speak over.
- `End_Event_Retired_Easy` has a message, but no speech state posts it, so the original's guide is silent after
  every retirement [D].

## 2. Rules for the extra lines

- They are ordinary messages added to the loaded rule table. The original's queue, the seven seconds of silence,
  the play counts and the order of priorities apply unchanged.
- An extra message ranks behind every message of its event that the original has.
- After an encouragement other lines have to play before the next one.
- Where only a further take of a line exists, it joins the takes of the line in use. That adds variety, not talk.
- A line plays only when what it says is true. A set whose takes say different things is split.
- Two parameters that the original keeps at 0 have a value here: `numPiledUpCars` and `pileUpTime`, so its own
  message for a derby pile-up can play (four cars or more standing within ten metres for half a second, once a
  minute).
- The gaps are real ones, from the race progress. The original's gap conditions compare mean lap times.

## 3. Further takes of lines in use

| Line in use | Added takes |
|---|---|
| Grid intro: rival of a key team, pole position, runner-up | 17, 4 and 4 |
| Derby intro | 10 |
| Offer without damage | 1 |
| Clean start, first place, close finish, last lap in a one-two | 1, 1, 2, 1 |
| All, front and rear tyres worn | 2, 1, 1 |
| Heavy impact: "are you all right?" | 6 |
| Front wing lost: the right half | 2 |
| Team mate's engine blown (14 team mates), team mate second | 15, 1 |
| Jiro Shimadoi out; Ravenwest in the lead | 1, 2 |
| Le Mans body damage | 1 |
| Derby: several cars out at once; pile-up | 1, 1 |
| Great drift (Japan) | 3 |
| Garage: an event won; the reminder of the driver offers | 4, 1 |
| Driver offers 21 and 42 | 2 (four offers) |

## 4. Lines with a message of their own

| Line | Plays when |
|---|---|
| Five seconds behind the winner; three seconds behind third | second or fourth, the gap at that value |
| Encouragement | a clean stretch in one place; "one more car" only in fourth; "gaining on him" only while the gap to the car ahead shrinks; "stay in that pack" only with cars close ahead and behind |
| Last lap: better the place for the podium | the last lap, after its first stretch, in fourth to sixth, not the event's last race |
| Windscreen gone; front or rear bumper hanging | the part's state has just changed |
| One headlight, both headlights broken | Le Mans |
| Sponsors will not pay | the career, a sponsor on the car asks for no damage, and the car is badly damaged |
| Team mate has the fastest lap | the team mate sets the race's fastest lap, from the second lap on |
| Both cars of a team out (eight teams) | Le Mans; "both" only with two cars entered |
| Penalties cost a place | Pro Touge: both legs driven, first on the road, second with the penalties |
| First race: a crash | the first career race |
| Flag touched; in the flag zone; keep to the line | Drift Battle |
| Derby: wrecks and barrier hits by name | the named driver, the wrong names of section 1 put right; others get the line without a name |
| Derby: on the roof; eliminated | the player's car |
| Le Mans: 24 hours completed | at the finish in places 7 to 14, for which the original has no line there |
| After a retirement: try an easier level (3 takes), or another event on the easiest level (3) | back in GRID World, only if the guide has nothing else to say |

## 5. Lines left out

| Lines | Why |
|---|---|
| 14 of the demo, 7 for online hosts, one that names a button of the demo | no such situation (owner) |
| Spare drivers Tom Byrne and Hiromi Nagako, 16 | no such drivers in the game |
| Lost wheel, 2 | a lost wheel ends the race, and the line says to drive on |
| Disqualified for the wrong way, 3 | the game does not disqualify |
| Introductions of 15 driver offers | the offers do not exist |
| Track record, 2 of 3 takes | no lap records of the whole track in the port |
| Derby countdown | would miss the start lights |
| Off-road past, 2 | row 832 |
| A joke about a random team name | nothing here makes one up |
| Second take of the 24 Hours' win, first race won | the same moment has a line already |

## 6. The code

- `grid_tools::speech::extra`: the takes, speeches and messages; `Bank::load` and `Rules::load` add them when
  `extra_content::cut_content()`. `extra::View` carries what the app knows beyond the original's parameters,
  `extra::Collector` turns it into the `extra...` parameters. A passing event stays known for 1.5 s (damage 8 s).
- The race clock stops with the last car's finish, and the penalties' result of a Pro Touge is known only then.
  `speaks_on` lets the engineer speak up to 8 s longer in that case.
- `speech_sound.rs` `extra_view` fills the view. `[game] speech_sponsor_no_damage` comes from the career.
- `career/guide.rs` `extra_after_event` and `career_screen/voice.rs`: the garage.
- Tests: with the switch off the table equals the shipped one; every file exists; each situation plays its line;
  the pauses hold.
