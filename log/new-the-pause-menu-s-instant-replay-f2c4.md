Fnew-the-pause-menu-s-instant-replay-f2c4 The pause menu's instant replay has sound (2026-12-24, Claude Code).
- Defect: an instant replay started from the pause menu was silent, in every release since F675 (31 October 2026). Found by recording the mix of every race type on the Linux test server with scripted pauses.
- Cause: docs/AUDIO_RESEARCH.md §33 read flow.bin as if `c_pause_set_audio_paused` enclosed the replay. It does not, and the audio manager's ReplayStateChange handler (0x431470 to 0x429640) sets Normal when a replay plays [O static]. The neighbour handler 0x41BC40 writes the wrong-way flag, which confirms the pairing of handlers and message names in 0x44C670.
- Fix: `engine_sound::mix_mode` plays a pause-menu replay in Normal, like one from the results. The menu's Paused returns when the replay ends.
- Not ported: PausedReplay while the replay is paused or wound (row new-pausedreplay-mix-2c60).
- Checks: the test `mix_mode_follows_the_state_flow` covers a replay from the pause menu, from the results and after a wreck. RECORDED
