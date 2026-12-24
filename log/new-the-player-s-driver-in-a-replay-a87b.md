Fnew-the-player-s-driver-in-a-replay-a87b The player's driver in a replay started from the cockpit (2026-12-24, Claude Code).
- Found while checking F1761: `exterior_driver::present` asked the live race's camera whether to show the player's
  driver (`Cameras::own_car`, `driver_head_hidden`). A race driven from the cockpit or a bumper view so had an empty
  own car in its replays, or a driver without a head. Every other user of that rule already used `camera::own_car`,
  which shows the whole car while a replay runs.
- The player's hands followed the live steering wheel, which stands still under a replay. They take the recorded
  front-wheel angles now, through the same formula as the live wheel (`cockpit::steering_with`).
- Test: `replayed_drivers_sit_in_their_cars` drives in the bumper view now and checks that the player's driver is
  hidden live and shown, with its head, at three times of both kinds of replay.
