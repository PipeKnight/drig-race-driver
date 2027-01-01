# The guide's voice in the career: when it speaks and which line (research)

26 December 2026, Claude Code. What the original's front end says in the main menu, the garage and the career's pages (backlog row 747).
Static research on the unpacked executable and the shipped data; nothing here was heard in a run.
[D] from `system/states.bin`, `system/flow.bin` or `audio/*.bin`; [V] read in the code; [I] inferred.

## 1. How a line is asked for

- `states.bin` holds 33 speech states of 18 classes [D]. Each names its line in `speech` (some also in
  `alternative_speech`), which is a **message name of `audio/eventSpeech.bin`**, the file of the race
  engineer (docs/SPEECH_AUDIO_RESEARCH.md section 1). The message gives the speech, its limits and the name
  phrase; the speech gives its variations in `audio/speech/<lang>/00_garage/`.
- In `flow.bin` a speech state is the **parent node of the page** it belongs to [D], so it is entered when the
  page is opened from outside and not when a page below returns to it with `back=true` inside the parent.
- Every class shares the enter function: virtual +0x38 decides whether to speak, +0x34 (0x586190) takes the
  message name from +0x3C and posts it to the speech manager (0x47B0F0 → 0x45EEA0) [V]. The knock-out tree
  posts it as an event request instead (0x47B0A0 → `speech_request_event` 0x445220) [V].
- `stopOnExit=true` stops the voice on leaving the state (0x57EF30 → 0x470B40) [V].
- A **blocking** trigger (`StateBlockingSpeechTrigger`) keeps its page back until the line has ended; no
  way to skip it was found in the state [I]. Its enter function clears the queue and stops the voice first (0x57EFA0 → 0x470B60), then
  each update answers `NEXT` once nothing is queued or playing (0x57F010) [V]. It speaks only when no
  message is loading, pending or queued (0x5864C0) [V].
- The lines are the messages of the event `FE_SPEECH` (`isExternalTriggered=true`, group `General`) [D]. Posting
  (0x45EEA0) refuses a message whose `maxPlayCount` or `maxPlayCountInRace` is used up, or a full queue, and
  otherwise puts it into the engineer's own queue [V]. With `queueValue=0.5` a line that cannot start within half
  a second, because another one plays, is dropped.
- `maxPlayCount=1` makes most introductions play once per profile: the save holds **every message's total count**
  (written by 0x437B50, read by 0x437C60) [V], the race engineer's as well. `maxPlayCountInRace=1` limits
  `Available_Sponsors_Empty_Slots`, `Driver_Offers_Reminder`, `No_Vehicle_For_Event` and the two difficulty hints
  to once between two races [I: the race reset clears that count].
- The player's name comes first (`nameToSay`): `Names_Player/man/Man_Hello_`, `Man_WD_` or `Man_Hi_` + the audio
  name (0x465690 with 1) [V].

## 2. The rules

| State class (+0x38, +0x3C) | Speaks when | Line |
|---|---|---|
| `StateSpeechTrigger` (0x5861F0, 0x586210) | always | `speech` |
| `StateBlockingSpeechTrigger` (0x5864C0, 0x586210) | nothing is loading, pending or queued | `speech` |
| `StateSpeechMainMenuWelcome` (0x5863C0, 0x5862B0) | the first career race is done (0x4C7250) | `MainMenu_Welcome` while the team has no name, else `MainMenu_Welcome_With_Team` (0x57EF60) |
| `StateCurrencySpeechTrigger` (0x5861F0, 0x58E0C0) | always | `FirstObjective_` + `currency.name_string_id` of the profile's nationality |
| `StateSeasonSpeechTrigger` (0x5861F0, 0x58E1B0) | always | `Begin_Season_` + the season number up to 5, then `Begin_Season_Other` |
| `StateSpeechCareerMenu` (0x586560, 0x5862B0) | a sponsor slot is empty and the team has more sponsors than it placed (0x586640); else when the count of own events entered (profile +0xC8, 0x5E94A0) is a multiple of `triggerEvery` = 5, above 0, and the career rank is above rookie | the first case `Available_Sponsors_Empty_Slots`, the second `Driver_Offers_Reminder` |
| `StatePreEventOptionsSpeech` (0x508060) | the last three events (race history +0x1D8, written by 0x60A960 and, for a retirement, 0x60F950) and the difficulty: all three on the podium and the level below the highest suggested one; or none of them and the level above the lowest | `Event_Options_Too_Easy`, `Event_Options_Too_Hard`; the suggested levels 1 to 5 of the data are 0 to 4 in the code |
| `StateNewDriverSpeechTrigger` (0x5240D0, 0x55B860) | always | `Team_Mate_First` without a team mate before; else `Team_Mate_Better` when the new one ranks at least as high as the old one, `Team_Mate_Worse` otherwise [I: the compared driver value +0x18 is the rank] |
| `StateCareerPodiumSpeech` (0x529090) | once per rank and region tier (flag `speech_podium_rank_%01d_tier_%01d`), when the tier has six events besides the head-to-head [I] and at least four of them were won (event record +0x64, 0x4E77A0) | `Suggest_Head_to_Head` |
| `StateReputationScreenSpeech` (0x521730) | less than `triggerWhenBelow` = 0.2 of the event's reputation pot is left (0x4CA6D0), the event gave no licence (payout +0x80, set by `event_reputation_gain`) and `presented_first_garage` is set | `End_Event_No_Rep_Remains` |
| `StateLicenseSpeechTrigger` (0x5217C0, 0x508D30) | the event's region is not International or Le Mans (payout +0x78, 0x4CAF50) and it was no bracket [I], and the region's reputation has reached `encourageWhenAboveFraction` = 0.8 of the next licence's | `near_<region>_<licence>`; else `Leaderboard_Driver_Top` on reaching the first place of the driver rankings |
| `StateTriggerRewardsBankAccountSpeech` (0x542E70, 0x521C60) | see section 3 | see section 3 |
| `StateDriverLeaderboardSpeech`, `StateTeamLeaderboardSpeech` (0x59B3B0, 0x5587F0) | CAREER_RESEARCH.md section 7 | the milestone's line, else `Leaderboard_Driver_Climbing`; the team board has milestones only (`speech=UNUSED`) |
| `StateVehicleSelectSpeech` (0x5567D0) | the team owns no car of the event | `No_Vehicle_For_Event` |
| `StateVehicleUnlockSpeechTrigger` (0x586280) | always | `Reward_Head_To_Head_Won`, after the last one (payout +0x88 [I]) `Reward_Head_To_Head_Won_Final`, which `eventSpeech.bin` does not have: silence [D] |
| `StateSpeechDescribeLivery` (0x586280) | always | `Starting_Team_Livery_mustang`, both names the same in the shipped data |
| `StateSpeechKnockoutTreeTrigger` (0x513EA0) | the player's bracket round is over | `Knock_Out_Player_Won`, `Knock_Out_Player_Lost` |

## 3. The bank account page (0x542E70) [V]

The event's record (filled by `populate_loading_event` 0x4EF3B0) says whether it was a driver offer (+0x1C), one
of its two test objectives (+0x1D, +0x1E [I: the in-memory kinds 5 and 6]), whether the player came first, for an
offer with the objective met (+0x21), and how many sponsor objectives were met (+0x24). In this order, the first
that applies:

1. The team is founded and has no name yet (0x4DA3B0): `startingTeam`.
2. A money milestone (0x53E850): the balance in the player's currency (0x4DA6D0, 0x521EA0) is the highest so far
   (`speech_last_money_milestone`) and passes the highest milestone at or below it.
3. The event was won and paid more than any before (`speech_biggest_event_win`, 0x530B50). The amount is kept
   always and spoken only once the team has a name: `biggestWinEver`.
4. The sponsors (0x521CE0): no driver offer, no sponsor objective met, every sponsor on the car of a rank below
   the career's, and one of the career's rank waiting: `lowRankedSponsors`.
5. The event was won: `genericWin`.

A won test drive adds `onlyCompetitorSuffix` to 3 and 5. `tooManyWinSponsors` is read from the data (+0x104) and
used by no code found.

## 4. Where the flow puts them [D]

| Moment | Lines |
|---|---|
| Main menu from the start | welcome |
| GRID World opened after a race | first objective (after the first race), second and third garage, first sponsor, new team mate, head-to-head reward, team name asked for and entered, livery |
| GRID World's menu | sponsors, driver offers reminder |
| Driver Offers, first visit | `Driver_Offers_Intro` (blocking) |
| My Team | `Intro_Team_Management`; Driver Rankings and Team Rankings with `Intro_Leaderboards_drivers`, `_teams` (blocking), then the ranking comment |
| Race Events | `Starting_Team_Event_Podium`; on a tier the head-to-head hint; `Accept_Head_to_Head` (blocking) |
| Select Car | `No_Vehicle_For_Event`; eBay `Intro_Ebay_Buy` (blocking), `Ebay_Buy_Help` on button 4 |
| Race Options | `Intro_Event_Options`, then the advice on the difficulty |
| View Cars, sell on eBay | `Intro_Ebay_Sell` (blocking), `Confirmed_Ebay_Sell` |
| Rewards | reputation, licence, bank account |
| New season | the two rankings, then `Begin_Season_N` |

## 5. The port

`grid_tools::career::guide`: `Guide` reads the speech states from the installation and `Guide::line` answers which
message a page posts; `speech::Manager::post`, `busy`, `silence` and the totals play it. What the guide remembers
is `Career::guide` and goes into the career save. In the app, `guide_voice` (`GuideVoice::open`, `leave`,
`store`) speaks on the Codriver group of the front end's mix, and one system, `career_screen/voice.rs`, compares the
page on show with the last one and opens the states of section 4 on the way in. The way back from a page below stays
silent, as the original's `back=true` links pass the parent by. Help on the eBay buying page goes past the queue
(`GuideVoice::help`).

Different from the original:

- A page with an introduction that blocks opens at once; the line plays over it and ends when the player leaves
  (AUTHORED: the port has no waiting step in front of its pages).
- Without the 3D garage, whose scenes speak their own lines (GARAGE_WORLD.md "Presentations"), the lines of the garages,
  of the sponsors and of the founded team are spoken on entering the page behind them. The original never reaches the scene of a car won (GARAGE_WORLD.md "Presentations").
- The hint on a tier takes the highest open tier of the region, as the port has one page for all of them [I].
- The two lines of the bracket (row 575) have no page to belong to.

With extra content the page's own lines may be followed by a recording that no message names
(`GuideVoice::afterwards`): the off-road lines of [CUT_CONTENT.md](CUT_CONTENT.md) section 5.2.

## 6. Not established

- The team mates' compared value, and the flags marked [I] above.
- Whether the front end's voice lowers the music as the engineer's does.
