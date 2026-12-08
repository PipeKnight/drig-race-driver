# DRIG achievements in RecompLauncher

Use the RecompStore developer hub to publish the achievement list on DRIG's RecompLauncher page.

DRIG saves achievements in the player's data directory and shows new unlocks on the race results screen. When launched from RecompLauncher, DRIG also sends the events over the `RL_SESSION` channel. The transport is a named pipe on Windows, a Unix socket on macOS and Linux, and a loopback TCP connection authenticated with the key in the launch intent on Android.

## Reference catalogue

The [complete JSON catalogue](recomplauncher-achievements.json) contains 54 entries in GameFAQs
order, including the original titles, descriptions, and Xbox gamerscore. The [CSV](gamefaqs-achievements/achievements.csv)
maps all 54 entries to the original PNGs preserved in this repository. Format 1 uses a standard
star instead of the PNGs.

The [full format-1 JSON](recomplauncher-achievements-format1.json) keeps the 54 IDs, event names,
titles and descriptions, but rounds the Xbox score to the closest of **5, 10, 25, or 50**.
The changes are 15 → 10, 20 → 25, 30 → 25, 35 → 25 and 40 → 50; no score in this
catalogue is exactly between two allowed values. The Xbox reference is unchanged.

**Do not publish the full list yet.** DRIG emits 23 of the listed events (the entries with
`"implemented": true`); the other 31 cannot unlock today. Use the three-entry smoke-test
payload for a playable draft.

## Upload the test set

RecompLauncher's achievement service is currently in alpha.

1. Sign in to the [RecompStore developer hub](https://recompstore.com/hub) and claim `drig-race-driver`.
2. Under **PC recomps → Achievements**, create a list, paste the [DRIG test JSON](recomplauncher-achievements-smoke.json), and save it as a draft. If the section is unavailable, use the [RecompLauncher submission form](https://recomplauncher.com/submit) or the project's Discord.
3. Test the draft with a DRIG build that supports `RL_SESSION`. After testing, set `versions` to the version of the first public release that includes the client and submit the list for review. The draft JSON omits `versions` so it can be tested with local builds.
4. After publication, confirm that all three entries appear in the **Achievements** tab for DRIG.

RecompLauncher stores unlocks by numeric `id`. DRIG sends the string in `event`. Keep both stable after publication. The three titles and point values follow the [Xbox 360 reference](https://gamefaqs.gamespot.com/xbox360/939160-grid/achievements), and their descriptions reflect the race conditions implemented in DRIG. The project owner recorded permission to use the Xbox achievement names, descriptions and icons. Format 1 uses the same star for every achievement. The [full 54-entry reference](ACHIEVEMENTS.md#xbox-360-reference-and-drig-events) also records the planned events and links the archived original icons. The [RecompAchievements specification](https://github.com/elripalda/RecompAchievements/blob/main/docs/SPEC.md) defines the upload format and channel.

| ID | Title | Event | DRIG unlock condition | Points |
|---:|---|---|---|---:|
| 1 | New Kid on the Block | `first-classified-finish` | Finish a circuit race against opponents with a classified result | 5 |
| 2 | First Win! | `first-circuit-win` | Win a circuit race against opponents | 10 |
| 3 | Flashback & Win | `flashback-circuit-win` | Win a circuit race against opponents after using Flashback | 5 |

## Test in game

- Use a separate player profile. Launch DRIG from RecompLauncher and finish a regular Race Day circuit race against opponents. For a test with one new unlock per race, finish the first race below first place, win the next race without using Flashback, then win after using Flashback. Check the unlocks against the table.
- Launch DRIG directly with the same data directory and check that local achievements still work. When that directory is used in the next launcher session, existing unlocks are imported as **Casual**. A new qualifying finish in a live session can promote an unlock to **Ranked** under the launcher's rules.
- To test a dropped connection, stop the test channel, finish a qualifying race, then reopen the channel at the same endpoint. DRIG saves the unlock locally and retries queued events when the connection resumes in the same process. If the game exits first, the saved unlock is imported in the next session.
- Use `GRID_ACHIEVEMENTS_CHECK=1` for local diagnostics. Races run with this switch award local achievements and send no live unlocks to RecompLauncher.
- On Android, use a RecompLauncher build with achievements support and start DRIG from a closed state so it receives the channel in its launch intent. Test both a fresh launch and relaunching after closing the game.
