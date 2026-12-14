# Variable refresh (G-Sync, FreeSync) and the frame rate limit

How DRIG presents frames on Windows, whether a G-Sync or FreeSync display can follow its frame
rate, and the frame rate limit added for it (owner request of 14 December 2026, OWNER_QUEUE Q54,
backlog rows 409 and 410). Labels: [O] observed on this PC or in the source, [I] inferred, [N] not
measured.

## 1. Short answer

- [O] DRIG presents with a flip-model swap chain on DX12 and through the NVIDIA driver's Vulkan
  swap chain on Vulkan, the default backend on this PC. Its default present mode, `fifo`, waits
  for vsync. A variable refresh display can follow such a game when the driver lets the game's
  window own the screen. "Fullscreen" in DRIG is borderless, never exclusive.
- [I] So G-Sync and FreeSync should work in fullscreen (borderless) when the driver allows
  variable refresh for that case, and in a window only with the driver's "windowed and full
  screen" option.
- [N] Nobody has confirmed it at the display yet. This session has no admin rights, so PresentMon
  and ETW cannot read the display's timing (FRAME_STEPPING.md section 7 had the same limit). The
  check in section 5 needs the owner's monitor or an elevated PresentMon run.
- [O] Variable refresh needs a frame rate a little below the display's maximum; at the maximum,
  `fifo` waits for vsync again and adds a frame of latency. DRIG had no limiter. It now has
  `[video] fps_limit` and a Frame rate limit row on the Video screen (section 4).

## 2. The swap chain on this PC

The test PC: NVIDIA GeForce RTX 4070 (driver 32.0.16.2147, `621.47` in Vulkan terms), LG 32GK850G
(a monitor with a G-Sync module), 2560x1440 at 165 Hz. Windows has `SwapEffectUpgradeEnable=1`
in `DirectXUserGlobalSettings` ("Optimizations for windowed games" on).

- [O] Backend. The `renderer adapter=... backend=...` line (scene_setup.rs) of the stored desktop
  runs under `local/` says `backend=Vulkan` on 768 lines and `backend=Dx12` on one (a forced DX12
  run). gpu_recovery.rs picks Vulkan first; `WGPU_BACKEND=dx12` picks DX12.
- [O] DX12 (wgpu-hal `dx12/mod.rs`, vendored): the swap chain is `DXGI_SWAP_EFFECT_FLIP_DISCARD`,
  created with `DXGI_SWAP_CHAIN_FLAG_ALLOW_TEARING` when the system supports tearing. `fifo`
  presents with sync interval 1; `auto_no_vsync` (Immediate) with sync interval 0 and
  `DXGI_PRESENT_ALLOW_TEARING`; Mailbox with sync interval 0 without the tearing flag. Sync
  interval 1 on a flip-model swap chain is the case G-Sync and FreeSync drive at a variable rate
  when the window is in independent flip [I].
- [I] Vulkan on NVIDIA: the driver presents either natively or "layered on DXGI swapchain",
  chosen by its "Vulkan/OpenGL present method" setting (default Auto). On the layered path the
  game gets the same flip model as DX12. On the native path, variable refresh in a borderless
  window depends on the driver's G-Sync mode. Which path this driver takes was not read.
- [O] Window modes. `[video] window = fullscreen` (and `--fullscreen`) is
  `WindowMode::BorderlessFullscreen` (settings.rs); DRIG never asks for exclusive fullscreen. A
  borderless window that covers the screen is promoted to independent flip by Windows, which is
  what variable refresh needs in a "fullscreen" game [I].

## 3. Present modes and refresh pacing with variable refresh

- `fifo` (default): no tearing. With variable refresh and a frame rate below the maximum, each
  frame is shown when it is ready [I]. At or above the maximum it waits for vsync.
- `auto_vsync` (FifoRelaxed where supported): a late frame is shown at once. With variable
  refresh it behaves like `fifo` below the maximum [I].
- `auto_no_vsync` (Immediate on DX12 and Vulkan): no waiting and tearing above the maximum.
- `[video] refresh_pacing`: holds frames to an even share of a fixed refresh (165 Hz: 82.5, 55)
  when they cannot keep up. On a variable refresh display that share is not needed, and it caps
  the rate lower than the frames allow. The default `auto` is off on Windows and Linux, so the
  owner's PC already runs without it. The Video screen now has a Refresh pacing row for it.

## 4. The frame rate limit

`[video] fps_limit = off | below_refresh | N` (refresh_pace.rs `Limit`, AUTHORED):

- `off` (default): no limit; nothing changes for players who do not set it.
- `below_refresh`: the display's rate minus rate²/3600: 60 Hz -> 59, 144 -> 138.2, 165 -> 157.4,
  240 -> 224 (at least 1 below). The margin is wider at high rates because the sleep's error is a
  larger part of a short period. NVIDIA Reflex is reported to use the same formula for its
  automatic cap; that is an interpretation, not checked against Reflex [I]. The rate is read from
  the monitor the window is on, once a second, so the cap starts about one second after the
  window opens and follows a move to another monitor.
- `N` (20..1000): a fixed cap.

The limit is one more input to the existing pacer: the race and the menus sleep at the end of
each frame (the `Last` schedule) to the lowest of Android's `refresh_hz` cap, this limit and the
refresh pace. The Video screen's Frame rate limit row (Off, Below refresh, 30, 60, 72, 90, 100,
120, 144, 160, 200, 240 FPS) changes it at once and saves it with the other `[video]` keys. Tests:
`refresh_pace::tests::limit_parse_key_and_rate` and `limit_sleeps_to_the_cap`,
`front_end::tests::video_screen_cycles_undoes_and_saves` and `fps_limit_and_pacing_save_and_apply`
(the row reaches a running pacer).

Phones: the same key and row apply on Android. Android's own cap (`refresh_hz`, 60 by default)
stays; the lower of the two applies.

## 5. How to check variable refresh on a display

On the owner's PC (G-Sync monitor), with `[video] window = fullscreen`:

1. NVIDIA Control Panel, Set up G-SYNC: enable it for full screen mode (and for windowed mode to
   test a window). Display menu: tick "G-SYNC Compatible Indicator" (or "G-SYNC Indicator").
2. Start a race with the FPS counter on and Frame rate limit at 97 FPS (an off-divisor rate of
   165 Hz).
3. With variable refresh, the indicator shows G-SYNC on the DRIG window and the car moves evenly.
   Without it, 97 FPS on a 165 Hz display alternates one and two refreshes (6.1 and 12.1 ms) and
   pans judder.
4. To test the Vulkan present path, repeat with `WGPU_BACKEND=dx12` (DX12) and compare.

With admin rights, `PresentMon --process_name grid-app.exe` shows `PresentMode = Hardware:
Independent Flip` (or `Composed: Flip`) and display intervals of about 10.3 ms at a 97 FPS limit
under variable refresh, against alternating 6.1 and 12.1 ms without it.

## 6. Open

- Row 409: the display-side check of section 5 (owner or an elevated PresentMon run).
- Row 399: window mode and resolution have no menu row yet.
