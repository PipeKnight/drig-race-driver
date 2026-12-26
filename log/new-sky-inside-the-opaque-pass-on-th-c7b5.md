Fnew-sky-inside-the-opaque-pass-on-th-c7b5 Sky inside the opaque pass on the desktop, OSD MSAA discarded at resolve (2026-12-26, Claude Code).
- Issue 102's held-back pair (row 788). Both changes keep the picture, and both have a switch.
- **Sky in the opaque pass** (`sky/main_pass.rs`, vendored `bevy_core_pipeline/src/core_3d/main_opaque_pass_3d_node.rs`):
  - The new optional resource `MainOpaquePassTail` draws after the skybox, inside the opaque pass. The sky's early phase uses it instead of its own pass, which loaded and stored the colour and depth targets once more.
  - The sky keeps its own pass while the ornament phase witness's stage A readbacks are armed, because they copy the target between the opaque pass and the sky.
  - Default: inside the opaque pass on the desktop. On Android the sky keeps its own pass until the phone's freeze series of row 788 is complete (owner: nothing that may add freezes on the phone lands unproven).
  - Switch: `GRID_SKY_OWN_PASS=1` forces the separate pass, `=0` forces the opaque pass.
- **OSD MSAA** (`osd_scene.rs`): the overlay's 4× MSAA attachment is transient and discarded at resolve on every platform; before, only macOS did this (G507). Switch: `GRID_OSD_MSAA_STORE=1`.
  - On Android the overlay draws with 1 sample (`SAMPLES`), so the change does nothing there. The Mali model's OSD saving in the issue 102 census came from the Linux build, which draws 4 samples.
- **Desktop before/after** on the Linux helper (RTX 4000 SFF Ada, Vulkan, windowed 1920 × 1080, Enhanced, SMAA, autopilot 2000 ticks, ABBA, two runs per arm, focused window, other programs' load 0.15–0.46 cores):
  - One binary for both arms; the reference arm sets `GRID_SKY_OWN_PASS=1 GRID_OSD_MSAA_STORE=1`. The logs confirm `in_opaque_pass=true` only in the candidate arm.
  - The first run of the series (Donington, candidate) included a cold start (51 windows instead of 36) and is left out below.

  | Track | Arm | FPS | gpu_ms | render_ms | g_opaque | g_transp |
  |---|---|---|---|---|---|---|
  | Donington | candidate | 113.5 | 7.85 | 8.63 | 0.89 | 3.98 |
  | Donington | reference | 113.8 / 113.8 | 7.83 / 7.92 | 8.66 / 8.65 | 0.90 | 4.00 |
  | Milan | candidate | 76.7 / 80.0 | 11.47 / 11.69 | 14.27 / 12.57 | 1.38 | 6.79 |
  | Milan | reference | 80.2 / 79.5 | 11.58 / 11.72 | 12.44 / 12.56 | 1.37 | 6.92 |

  - g_opaque and g_transp are means over the arm's runs in the table. The second halves of the runs agree within 0.5 FPS (Donington 120.1 against 120.2 and 119.9, Milan 87.5–87.9 against 87.3–87.8).
  - **So on the desktop the pair gives nothing measurable**: GPU time and the pass times are within ±0.1 ms, and FPS is within run-to-run noise.
  - An immediate-mode desktop GPU does not pay a pass's load and store the way a tile GPU does. On the Mali-G68 model the gain is in the earlier census (one full-frame load and store less), and that phone class is what issue 102 is about.
- **Phone** (android-notes, Adreno 740, build c0df53ca5dfe, three races per arm, scrcpy running in all of them): freezes ≥ 380 ms were 1.31 a minute with both changes, 1.16 without. FPS (about 45) and GPU time (15.2–15.6 ms) did not differ.
  - That is within the plan's limit, but three races cannot clear a difference of that size, so the Android default stays the separate pass. The full series is in row 788.
  - The light-loop and tree-card test comes first at the next phone slot.
- **Checks.**
  - Pictures: in the issue 102 round checks (F1875) both changes were part of the candidate; exact pictures at 1920 × 1080 stayed within noise.
  - Clippy for grid-app on the server, run on this commit's code: see the push. The gate runs on the PC (vendored bevy_core_pipeline).
