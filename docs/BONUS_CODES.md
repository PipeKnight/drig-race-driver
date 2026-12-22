# Bonus codes

The original has 15 bonuses that a code typed into the front end unlocks. Four change the race (no damage, AI driver, speed boost, repulsor field), one opens every race day and ten unlock cars. In normal play none is active, so the port's race behaviour matches the original without them.

Code: not ported (FIDELITY_BACKLOG row 530). Static reading (F1686) of the shared master project, 22 December 2026 [static]; nothing here was run.

## The bonus table and its states

- `bonus_unlock_ids` (`DB2A38`) holds the 15 database ids of the `bonus_unlock` rows. `load_bonus_unlocks` (`628D50`) matches them by `description_string` against `bonus_unlock_names` (`DB29FC`):

  | Slot | Name | Kind |
  |---:|---|---|
  | 0 | all_race_day | unlock |
  | 1 | no_damage | gameplay |
  | 2 | ai_driver | gameplay |
  | 3 | speed_boost | gameplay |
  | 4 | repulsor_field | gameplay |
  | 5–14 | all_touring_cars, all_gt_cars, all_prototype_cars, ebay_car, all_muscle_cars, all_drift_cars, micromania_car, play_racing_car, g_tech_racing_car, foto_racing_car | car unlocks |

- Each bonus has a state in the profile's bonus map (record `+0x14`): **0 locked, 1 unlocked, 2 active**. `653E60` reads it.
- `set_bonus_state` (`657060`) writes it:
  - The first non-zero state of a bonus that has `bonus_vehicle_unlock` rows (`628F50`) awards their vehicles (`6563A0`, columns `vehicle_id` and `award`).
  - For the four gameplay bonuses, state 1 calls `bonus_option_lock` (`653F90`) with 1 and state 2 calls it with 0.
- `bonus_option_lock` (`653F90`) sets four flags when its argument is 1 and no gameplay bonus is active. Otherwise it clears them. The flags are manager `+0xD0` → `+0x3E70`, `+0xCC` → `+0xF0`, `5B79B0(flag)` and an object's byte `+0x168B`. [I: they gate something an active bonus must not count towards, probably records or ranked play; not traced.]

## Who changes a state

- **Code entry** `4DF110(text)`, from `51B6C3`:
  - The text is compared case-insensitively (`stricmp`, `A66760`) with six fixed strings (pointer table `DAAFE8`). A match selects slot 9 to 14 (all_muscle_cars, all_drift_cars and the four promotional cars).
  - Otherwise a 14-character text is decoded and checked by a library at `A91DB0`–`A97040` with a 0x20E-byte key blob at `CC0508`. [I: a signed code.] A decoded number n from 1 to 9 selects slot n − 1: all_race_day, the four gameplay bonuses, all_touring_cars, all_gt_cars, all_prototype_cars or ebay_car.
  - `4C7EA0(n)` then sets the slot to 2, unless it is already unlocked. It returns 0 for done, 1 for an invalid n and 2 for already unlocked.
  - A port cannot issue valid 14-character codes. The fixed strings are game data and are not repeated here.
- **Bonus menu**, `4C7E10(id, on)` from a method at `560630` (vtable `CCED38`): it toggles an unlocked bonus between 1 and 2.
- **Profile load**, `657180` (vtable `CE9098`): after the sub-loaders it writes every bonus again with state 2 turned into 1. A loaded profile therefore starts with every bonus unlocked but none active. [static; the call order is not traced]
- `grant_all_global` (`4DD090`) sets slots 1 to 14 to 2, or to 1 where `657060` awards no vehicle.

## Effects at race reset

`apply_gameplay_bonuses` (`6561F0`) is called only from `race_reset_handler` (`65B2C0`, at `65B8C3`). It reads the player's vehicle through `9EE380(0)` `+0x24`. With bonus state 2:

| Bonus | Write | Port |
|---|---|---|
| ai_driver | object `+0xC4` → `+0x440` = 0 | reader not traced |
| no_damage | vehicle `B13` = (state != 2), written at every reset | B13 is the port's damage switch (`source_vehicle.rs`, `grid-world` `body_impact.rs`, `vehicle_handling.rs`), 1 in normal play |
| repulsor_field | vehicle `+0x308` = 1 | the push-apart branch of `9EF360` ([BODY_IMPACT_HANDLER](BODY_IMPACT_HANDLER.md)); not ported |
| speed_boost | `9BA420` on the vehicle: `+0xDE4` = 1, `+0xDE8` = `+0xDF8` = −1, `+0xDEC` = 1, `+0xDF0` = `+0xDF4` = 0 | the boost block of [RACE_HUD](RACE_HUD.md) "Boost"; stock cars carry 0, vehicle preparation rejects non-zero, the mechanic is not traced |

## Port

Nothing is ported. A port needs:
- the 15 states in the profile, with the load rule;
- the bonus menu toggle;
- the four race-reset writes and the mechanisms they switch on (the repulsor branch, the boost block, the AI driver switch).

The boost mechanic is row 558; what `653F90` gates and the `+0x440` reader are row 559.
