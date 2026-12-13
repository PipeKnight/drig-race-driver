Fnew-replay-audio-camera-72be Row 211: a replay is heard through the audio camera of its shot (2026-12-13, Claude Code).
- Task: the coordinator's open audio rows by player impact; row 211 (the replay's audio camera).
- RE [O]: 4139F0 sets the group-mix camera (+0xC1C) per frame from 0x421AA0 while the in-race flag (+0x34D5F) is set: EndOfRace (+0xBF0 == 6) → DetachedMultiCar, otherwise by view class 0 Chase, 1 Bonnet, 2 DetachedMultiCar, 3 Internal. A replay runs through the same path, so it is heard through the camera of the shot it shows.
- Port: the replay session keeps the audio camera of the frame it shows (`Session::audio_camera`): a director shot is DetachedMultiCar, a car view takes its rig's class through the new shared `camera::rig_audio_camera` (also used by the live `Cameras::audio_camera`). `Listening::camera` prefers it and applies `audio_mix::Camera::in_mode`, which makes EndOfRace DetachedMultiCar for every caller.
- Result: row 211 closed.
- Checks: `cargo test --release -p grid-tools --lib audio_mix`, `cargo test --release -p grid-app --bin grid-app a_replay_is_heard`; the prepush tier is quoted below.
