Fnew-replay-views-from-the-car-move-b-1f71 Replay views from the car move between samples (2026-12-29, Claude Code).
- In a replay seen from the car (chase, bonnet, bumper, cockpit) the picture moves with the car in every rendered picture. Before, the view took a step per physics tick, so on a fast display the car shook against its own camera.
- `camera::replay_shot` blends the last two ticks of the view relative to the car. The trackside cameras had the same kind of fault and were repaired in F2044.
- Checks: `replay_views_move_between_ticks`, and all camera and replay tests on Linux in the release build.
