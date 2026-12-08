# DRIG achievements in RecompLauncher

Use the RecompStore developer hub to publish the achievement list on DRIG's RecompLauncher page. See step 4 of the [achievement plan](ACHIEVEMENTS.md) for the Xbox 360 reference and integration plan.

## Current support

- DRIG awards three achievements in circuit races, saves them locally, and shows new unlocks on the results screen.
- RecompLauncher passes the `RL_SESSION` channel when it launches a game. The game must connect and send events before the launcher can award the listed achievements. The [game-side integration](https://github.com/PipeKnight/drig-race-driver/pull/107) is in review. See the [RecompAchievements specification](https://github.com/elripalda/RecompAchievements/blob/main/docs/SPEC.md).
- RecompLauncher's achievement service is currently in alpha.

## Developer hub setup

1. Sign in to the [RecompStore developer hub](https://recompstore.com/hub).
2. Claim DRIG using the project ID `drig-race-driver`.
3. Open **PC recomps → Achievements** and create a draft list.
4. Use the JSON from the integration branch when testing a build from that branch. The example below documents the three original DRIG milestones. If the form asks for fields individually, enter the numeric ID and event string separately.
5. The owner recorded permission to use the original Xbox titles, descriptions and icons. See the [Xbox reference and implementation plan](ACHIEVEMENTS.md). Format 1 of RecompLauncher uses one standard star for achievements.
6. Test the list with a compatible build before submitting it for review. If the hub has no Achievements section, use the [RecompLauncher submission form](https://recomplauncher.com/submit) or its Discord.
7. Once published, confirm that three achievements appear on DRIG's RecompLauncher page.

## Example event list

```json
{
  "format": 1,
  "game": "drig-race-driver",
  "source": "events",
  "achievements": [
    { "id": 1, "event": "first-classified-finish", "title": "Across the Stripe",
      "description": "Finish a circuit race classified against opponents.", "points": 10 },
    { "id": 2, "event": "first-circuit-win", "title": "Clear Air",
      "description": "Win a circuit race.", "points": 25 },
    { "id": 3, "event": "flashback-circuit-win", "title": "Second Chance",
      "description": "Win a circuit race after using a Flashback.", "points": 25 }
  ]
}
```

| ID | Event | Title | Unlock condition | Points |
|---:|---|---|---|---:|
| 1 | `first-classified-finish` | Across the Stripe | First classified finish in a circuit race against opponents | 10 |
| 2 | `first-circuit-win` | Clear Air | First circuit race win | 25 |
| 3 | `flashback-circuit-win` | Second Chance | Win a circuit race after using Flashback | 25 |

The specification allows 5, 10, 25 or 50 points. Descriptions and points can be adjusted. Keep published numeric IDs and event strings stable. The hub may ask for additional fields.

## For players

Launch a compatible DRIG build from RecompLauncher to use the integration. A standalone launch still awards and stores local achievements.

## Verification

Test the game with the launcher, without the launcher, and after a dropped connection. Step 5 of the [achievement plan](ACHIEVEMENTS.md) describes the verification. Give new achievements their own numeric IDs and event strings.
