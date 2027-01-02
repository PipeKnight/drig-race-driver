# Android performance and look plan

**Status (2026-12-23)** · The default profile, with motion blur, runs at about 38 FPS on Donington and 30 FPS on Washington at 540 rows on a cool phone. 540 rows, half the screen, is now the least the phone renders. Motion blur costs about 1 ms of frame on Donington and nothing measurable on Washington; the 10 ms in series `s2` belong to the old second scene draw. Static car reflections cost about 0.5 ms of frame since the opponents' cars are batched. On Washington the main thread sets the frame, not the render thread or the GPU. The whole wanted look (shadows, lamps, reflections, far props) runs at 33 FPS on Donington, and at 27–29 FPS on Washington, where the default gets 28–32 (`look540`). GSR 2 works behind a switch: it costs about 2 ms of frame and leaves the default look at 35 FPS on Donington and 29 on Washington (`gsr2`). No soak has been run on this build, so nothing here says yet that a hot phone holds 30 FPS.

Goal (owner, 2026-12-22, Q66 in [OWNER_QUEUE.md](OWNER_QUEUE.md)): a stable 30–40 FPS on a Xiaomi 13 Ultra (Adreno 740) with the look of the Mac build: static car reflections, normal lighting and shadows, the Type2 grade and the other post-processing. No mirror views is fine. Grass may go if it cannot look right.

This file is the working plan. Details stay where they were measured: GPU in [ANDROID_GPU.md](ANDROID_GPU.md), CPU and heat in [ANDROID_CPU.md](ANDROID_CPU.md), ideas from other ports in [ANDROID_OPTIMIZATION_LEADS.md](ANDROID_OPTIMIZATION_LEADS.md).

## 1. How to read the numbers

- One frame at 30 FPS lasts 33.3 ms, at 40 FPS 25.0 ms. Three things run side by side, and the slowest one sets the frame: the main thread (`main_ms`), the render thread (`render_ms`) and the GPU (`gpu_ms`). A cut elsewhere saves heat but no time.
- FPS, `gpu_ms` and the pass times are medians over the race seconds of a run. p10 is the FPS that the slowest tenth of the seconds stays under.
- **The hot phone counts.** In a 15-minute soak the phone throttled after about 2 minutes and GPU time rose by 20–30 % ([ANDROID_CPU.md](ANDROID_CPU.md) section 4). Unless a row says otherwise, the runs below are cool (battery at most 36 °C, thermal status 0). A cool GPU frame must therefore stay near 26 ms to hold 30 FPS hot, and near 20 ms to hold 40.
- Series compare only runs of the same series. The game, not a recording, drives the scene, so two runs never draw the same frames.
- "Expected" means an estimate. Nothing is called a gain before three alternating pairs on the phone.

## 2. Measured runs

Common to all: DRIG `919b7033756f` plus local changes, Donington, 12 Lacetti, autopilot, 1067×480, 60 Hz, sound off, 130 s. Folder names are under `local/android-bench/` on the development PC; since 27 December 2026 they are in the HSE cloud, `R:/HSE/Projects/grid/evidence/2026/2026-12-27-android-notes/android-part*.zip`.

Series `s1`, 22 December, order L F N P P N F L L F N P. Each cell lists the three runs in that order. "Over 33.3" is the time the slowest of the three workers must lose for 30 FPS.

| Key | Setup | FPS | Main ms | Render ms | GPU ms | Opaque / transparent / shadow GPU ms | Over 33.3 |
|---|---|---|---|---|---|---|---|
| L | phone default (`lean`) | 25.1 / 26.8 / 25.2 | 27.7 / 26.5 / 27.3 | 36.6 / 34.5 / 36.5 | 25.1 / 24.6 / 24.8 | 14.9 / 1.9 / 0.7 | about 6 ms (frame 37–40 ms) |
| P | normal shadows, casters, MSAA and far props; lamps and reflections still reduced | 20.9 / 21.8 / 20.6 | 32.7 / 31.8 / 34.5 | 45.0 / 43.0 / 45.2 | 29.5 / 28.9 / 30.2 | 14.7 / 2.3 / 3.5 | about 14 ms |
| N | as P, with normal lamps and reflections | 20.7 / 20.2 / 20.2 | 32.9 / 33.3 / 34.8 | 45.4 / 46.3 / 46.2 | 30.7 / 30.5 / 31.6 | 14.5 / 4.3 / 3.5 | about 16 ms |
| F | as N, with the crowd edge replay (`full`) | 16.9 / 17.1 / 17.0 | 37.4 / 38.0 / 38.2 | 55.6 / 54.1 / 55.2 | 52.6 / 50.7 / 52.3 | 11.1 / 29.7 / 2.8 | about 26 ms |

Battery 31.5 °C at the start and 38 °C at the end. During run 10 the thermal status went to 3 and the CPU limits fell from 2.59/2.23 GHz to 1.92/1.84 GHz, so runs 10–12 (the third F, N and P) are hot runs. They still lie within 2 FPS of the cool ones.

What the runs say:

- **The render thread sets the frame rate in every setup, not the GPU.** In the default profile the frame is the 2.8 ms hand-over plus 34.5–36.6 ms of render thread, while the GPU needs about 25 ms. A GPU saving alone cannot bring 30 FPS.
- The largest render-thread parts in the default profile are `r_submit` 12 ms, `r_bind` 7–8 ms, `r_meshes` 5 ms, `r_encode` 5 ms and `r_prepare` 3.5 ms.
- The main thread needs 27 ms in the default profile: enough for 30 FPS, too much for 40.
- The crowd edge replay costs about 21 GPU ms and 9 ms of render thread. It must stay off on the phone.
- Normal lamps and reflections cost about 1–1.5 GPU ms and about 1 ms of render thread (`N` against `P`).

Series `s2`, the same day and build, order L W M C T G G T C M W L L W M C T G. All 18 runs passed at 34.6–35.6 °C, thermal status 0 and unchanged CPU limits (2.59/2.23 GHz, 92 % and 70 % of the cores' maximum).

| Key | Setup | FPS | FPS p10 | Frame ms | Main ms | Render ms | GPU ms |
|---|---|---|---|---|---|---|---|
| L | phone default (`lean`) | 26.2 / 24.8 / 26.0 | 21.0 / 19.6 / 20.5 | 38.1 / 40.3 / 38.5 | 26.4 / 28.1 / 27.1 | 34.5 / 37.2 / 35.2 | 24.6 / 25.1 / 25.1 |
| M | L without motion blur | 34.9 / 34.6 / 35.5 | 29.3 / 29.9 / 30.5 | 28.7 / 28.9 / 28.2 | 21.8 / 22.2 / 21.8 | 25.3 / 25.4 / 24.7 | 21.5 / 21.4 / 21.6 |
| W | normal lamps, shadows, casters and reflections, with the phone's single-threaded executors and no crowd edge replay | 20.7 / 20.8 / 20.4 | 17.3 / 17.2 / 15.7 | 48.2 / 48.0 / 49.1 | 31.6 / 31.8 / 32.2 | 44.7 / 44.5 / 46.0 | 29.8 / 29.9 / 29.6 |
| C | L with one staging copy for all mesh updates | 26.8 / 28.0 / 27.3 | 21.4 / 21.6 / 21.5 | 37.3 / 35.8 / 36.6 | 25.9 / 25.9 / 26.4 | 33.7 / 32.5 / 33.4 | 23.8 / 24.2 / 24.1 |
| T | L with lazy state tracking | 25.9 / 25.5 / 26.1 | 20.5 / 20.6 / 20.9 | 38.6 / 39.2 / 38.4 | 27.3 / 27.3 / 27.0 | 35.2 / 35.8 / 35.0 | 24.9 / 24.9 / 24.5 |
| G | L without the periodic log lines | 25.4 / 25.8 / 25.5 | 21.0 / 20.2 / 20.0 | 39.3 / 38.7 / 39.3 | 27.2 / 27.4 / 27.0 | 36.3 / 35.5 / 35.9 | 24.9 / 24.9 / 24.8 |

- In this build the motion blur, a second scene draw, cost about 10 ms of frame (series `s6` below has the figures after the change): 10 ms of render thread, 5 ms of main thread (longer frames also run more simulation steps) and 3.5 GPU ms. Every render-thread part shrinks without it (`r_bind` 7.1 → 3.8, `r_submit` 12.2 → 9.0, `r_encode` 5.1 → 3.5, `r_meshes` 5.5 → 4.5, `r_prepare` 3.5 → 2.4 ms).
- The look (`W`) costs about 10 ms of render thread and 5 GPU ms, and that is the look itself: this run kept the phone's executors.
- One staging copy saves about 2 ms of frame, half of it in `r_meshes`. All three runs beat all three default runs. An older single run had found nothing (F987).
- Lazy state tracking and fewer log lines gain nothing.

Series `s3`, the same day and build, motion blur off, single-sampled, shadow quality medium, order A S K D B B D K S A A S K D B. All 15 runs passed at 34.8–35.4 °C, thermal status 0 and unchanged CPU limits.

| Key | Setup | FPS | FPS p10 | Frame ms | GPU ms | Shadow / opaque / transparent GPU ms | Mean cost of frame |
|---|---|---|---|---|---|---|---|
| A | phone default without motion blur | 35.5 / 35.2 / 35.4 | 30.5 / 28.7 / 30.9 | 28.2 / 28.5 / 28.3 | 21.4 / 21.6 / 21.5 | 0.7 / 17.5 / 0.7 | — |
| S | A with normal sun shadows and small casters | 29.5 / 29.0 / 30.4 | 22.0 / 18.6 / 25.2 | 33.9 / 34.5 / 33.0 | 24.7 / 24.6 / 24.2 | 3.0 / 17.5 / 0.7 | +5.5 ms |
| K | A with normal lamps and reflections | 32.0 / 31.6 / 31.9 | 27.4 / 27.5 / 27.0 | 31.3 / 31.7 / 31.4 | 23.6 / 23.9 / 23.5 | 0.7 / 17.5 / 2.9 | +3.1 ms |
| D | A with the far props at their normal range | 35.6 / 35.7 / 36.3 | 30.6 / 30.4 / 30.9 | 28.1 / 28.0 / 27.5 | 20.6 / 20.6 / 20.5 | 0.7 / 16.5 / 0.7 | -0.5 ms |
| B | all of these normal | 28.7 / 28.2 / 28.9 | 24.0 / 22.1 / 23.6 | 34.9 / 35.4 / 34.6 | 25.1 / 25.3 / 25.4 | 3.1 / 16.4 / 2.5 | +6.6 ms |

- Sun shadows with small casters are the dearest part of the look, then lamps and reflections. The far props cost nothing measurable on this track, so the limit on them only takes something away from the picture. `s4` checks a second track.
- `B` leaves out the blur, so it shows what the look costs next to a free blur.

Series `s4`, the same day and build and the same setups, but **Washington with 12 Vipers** (`-Ini 'game.route=tracks/usa/washington/route_0;game.car=vip'`), order A D B B D A A D B. All 9 runs passed at 35 °C or less at the start, thermal status 0 and unchanged CPU limits.

| Key | Setup | FPS | FPS p10 | Frame ms | GPU ms | Shadow / opaque / transparent GPU ms | Mean cost of frame |
|---|---|---|---|---|---|---|---|
| A | phone default without motion blur | 30.8 / 30.8 / 30.7 | 26.4 / 26.8 / 25.9 | 32.5 / 32.5 / 32.6 | 25.1 / 25.6 / 25.1 | 0.9 / 20.6 / 1.2 | — |
| D | A with the far props at their normal range | 30.6 / 29.4 / 30.3 | 25.3 / 25.3 / 26.3 | 32.6 / 34.0 / 33.0 | 25.2 / 25.1 / 24.7 | 0.9 / 20.0 / 1.1 | +0.7 ms |
| B | the whole look: normal shadows, casters, lamps, reflections and far props | 24.4 / 24.1 / 24.7 | 17.7 / 18.2 / 20.5 | 41.1 / 41.3 / 40.5 | 29.6 / 29.2 / 29.5 | 3.4 / 19.1 / 4.2 | +8.5 ms |

- Washington is the harder track: the default without blur just reaches 30 FPS on a cool phone, and the whole look stays near 24 FPS. Its look costs more than on Donington, too.
- The far props cost 0.2–1.5 ms here (all three runs slower than all three default runs) and nothing on Donington.

Series `s5`, the same day and build, Washington with 12 Vipers, motion blur off, order A S G H R O O R H G S A G A H O S R. All 18 runs passed at 34.8–35 °C at the start, thermal status 0 and unchanged CPU limits.

| Key | Setup | FPS | FPS p10 | Frame ms | GPU ms | Shadow / opaque / transparent GPU ms | Mean cost of frame |
|---|---|---|---|---|---|---|---|
| A | phone default without motion blur | 30.7 / 30.4 / 30.4 | 25.0 / 25.7 / 25.6 | 32.6 / 32.9 / 32.9 | 25.4 / 25.8 / 24.9 | 0.9 / 20.4 / 1.2 | — |
| S | A with normal sun shadows and small casters | 26.4 / 26.6 / 26.1 | 21.7 / 21.0 / 20.4 | 37.8 / 37.5 / 38.3 | 28.1 / 27.7 / 29.1 | 3.3 / 20.5 / 1.3 | +5.1 ms |
| G | medium shadows: a 1024 map to 60 m with the normal soft filter, no small casters | 27.6 / 29.1 / 29.6 | 18.0 / 19.0 / 20.7 | 36.3 / 34.4 / 33.8 | 29.7 / 26.4 / 26.5 | 2.6 / 20.6 / 1.3 | +2.0 ms |
| H | G with the hard 2x2 filter | 27.9 / 28.5 / 28.4 | 23.0 / 24.3 / 24.6 | 35.9 / 35.1 / 35.3 | 29.0 / 29.1 / 29.3 | 2.5 / 22.1 / 1.3 | +2.6 ms |
| R | A with the lamps | 30.4 / 30.2 / 30.9 | 26.3 / 26.4 / 27.5 | 32.8 / 33.1 / 32.4 | 25.9 / 25.4 / 25.7 | 0.9 / 20.7 / 1.2 | -0.1 ms |
| O | A with the static car reflections | 27.6 / 27.6 / 27.8 | 24.4 / 24.3 / 24.4 | 36.2 / 36.2 / 36.0 | 29.0 / 28.9 / 28.7 | 0.9 / 20.6 / 4.7 | +3.3 ms |

- The lamps cost nothing measurable here, so the phone can have them back.
- The car reflections cost 3.3 ms, all of it in the transparent pass (1.2 → 4.7 GPU ms). The cube map is static already; the cost is the second, blended draw of the bodywork.
- Medium shadows cost 2.0 ms instead of 5.1. The hard filter saves nothing. The slowest seconds of G are lower than those of H (p10 18–21 against 23–25 FPS); why is not known.
- Only the main setups were measured on a second track, and no run combined medium shadows, lamps, reflections and far props. The parts added up to about 39 ms on Washington (estimate); `look540w` later measured 36–43 ms at 540 rows.

Series `s6` (Washington, 12 Vipers) and `s6d` (Donington, 12 Lacetti), DRIG `eb5236665` plus local changes that are off by default. This build batches the opponents' car parts, copies the mesh updates in one go and draws the blur from depth. Phone default profile, 1067×480, 34.8–35.4 °C at the start.

| Key | Setup | Washington FPS | Washington frame ms | Donington FPS | Donington frame ms |
|---|---|---|---|---|---|
| N | no motion blur | 29.8 / 30.6 / 30.5 | 33.6 / 32.8 / 32.7 | 40.5 / 41.5 / 41.2 | 24.7 / 24.1 / 24.3 |
| V | blur from depth (default) | 31.2 / 30.8 / 31.1 | 32.1 / 32.5 / 32.2 | 37.9 / 39.9 / 40.2 | 26.4 / 25.0 / 24.9 |
| P | blur as a second scene draw (`GRID_MOTION_DEPTH=0`) | 31.7 / 31.5 / 31.3 | 31.6 / 31.8 / 32.0 | 36.8 / 37.6 / 39.2 | 27.1 / 26.7 / 25.5 |

- One Donington run without blur (`s6d-06-N`, 42.7 FPS) is left out: the CPU limits fell and the thermal status reached 3 during it. A repeat (`s6e-01-N`) takes its place.
- Donington: the depth blur costs about 1 ms, the second draw about 2 ms. Runs of one setup differ by up to 1.6 ms, so the gap between the two is not certain.
- Washington: no variant is slower than no blur. The main thread needs 26–27 ms plus about 5 ms of hand-over, more than the render thread (24–27 ms) and the GPU (23–26 ms). The depth blur takes about 2.4 ms off the render thread and adds about 2.4 ms on the GPU.
- The old blur cost 10 ms in `s2` and 2 ms here. Batching is the likely reason, because the second draw repeats every car part, but the two runs were on different builds. Series `s8` compares batching on its own.

Series `s9d` (Donington, 12 Lacetti) and `s9w` (Washington, 12 Vipers), same build and profile with motion blur on: fixed 480 against fixed 540 rows, order A, B, B, A, A, B. Every run started at 34.9 °C with thermal status 0 and unchanged clocks. Medians of the three runs of each setup:

| Track | Rows | FPS | Frame ms | p99 ms | Main ms | Render ms | GPU ms |
|---|---|---|---|---|---|---|---|
| Donington | 480 | 40.9 | 24.4 | 34.6 | 19.6 | 20.2 | 19.7 |
| Donington | 540 | 38.4 | 26.1 | 36.3 | 20.6 | 21.6 | 21.7 |
| Washington | 480 | 31.7 | 31.5 | 44.8 | 26.3 | 23.3 | 24.7 |
| Washington | 540 | 30.4 | 32.9 | 44.7 | 27.6 | 25.7 | 27.5 |

- 540 rows costs 1.6 ms on Donington and 1.4 ms on Washington, in every pair. The 27 % more pixels cost 2.0 and 2.8 ms of GPU time.
- Washington at 540 rows sits right at 30 FPS on a cool phone, without the wanted shadows, lamps and reflections. So there 540 rows and the wanted look need savings elsewhere first, on the main thread and the GPU.

Series `s10` (Donington, 12 Lacetti), 540 rows, DRIG `eb5236665` plus the upscalers behind `GRID_UPSCALER`. Phone default profile with motion blur. Order B, G, F, F, G, B, B, F, G; every run started at 34.8–35.0 °C with thermal status 0. Medians of the three runs of each setup:

| Key | Upscaler to 1080 rows | FPS | Frame ms | GPU ms | `g_ui` + `g_upscale`, GPU ms |
|---|---|---|---|---|---|
| B | bilinear (default) | 38.6 | 25.9 | 21.7 | 0.87 |
| G | GSR 1, one pass | 37.6 | 26.6 | 22.0 | 1.20 |
| F | FSR 1, two passes (EASU, RCAS) | 35.0 | 28.6 | 24.2 | 3.40 |

- GSR 1 costs 0.3 ms of GPU time and 0.3–0.7 ms of frame. The two setups differ by about as much as runs of one setup do.
- FSR 1 costs 2.5 ms of GPU time and 2.6 ms of frame in every run, and in still pictures it is hard to tell from bilinear.
- In motion GSR 1 flickers a little more. In 90 phone frames of the same drive (30 a second, Donington), the number of pixels that jump by more than 24 of 255 in brightness and back in the next frame rose from 1,343 to 1,736 a frame around the player's car, from 1,348 to 1,691 around the distant cars and fence, and from 1,703 to 1,923 on the verge. A sharper filter raises contrast and with it this count, so the figure says that shimmer can grow, not that a player sees it. The owner watched the recording on 22 December: both look fine. So bilinear stays the default, because it is cheaper and flickers less, and GSR 1 stays a switch (`GRID_UPSCALER=gsr`).

Series `s12`, the same build and profile with `render_height = auto` (540 to 720 rows, aiming at 35 FPS), two runs a track, every start at 34.9 °C with thermal status 0:

| Run | Track | FPS | p10 FPS | Frame ms | Rows |
|---|---|---|---|---|---|
| `s12-01-U` | Donington | 35.9 | 30.4 | 27.8 | moved between 540 and 708 |
| `s12-03-U` | Donington | 37.3 | 31.4 | 26.8 | moved between 540 and 636 |
| `s12-02-V` | Washington | 26.3 | 20.0 | 38.0 | **held at 720 for the first minute** |
| `s12-04-V` | Washington | 29.9 | 25.7 | 33.5 | 540 for almost the whole race |

- On Donington the controller trades spare time for rows and stays near its target.
- In `s12-02-V` the first step down fell into the slow first seconds of the race (72 ms a frame). The next second was still slow, so the controller judged that rows do not matter and held 720 for a minute. The fix ends such a hold once the held height runs much faster than when it was tried. A unit test covers it.
- Series `s13`, three Washington runs with the fix: 540 rows after the first seconds, 30.2 / 29.9 / 29.9 FPS, p10 26.4 / 24.6 / 26.5, 33.1 / 33.4 / 33.4 ms. None of them fell into the long hold, so they do not show the rule at work.

Grass (`grass`, `grassw`: off against high, the same recorded moments, 540 rows): on Donington it is green and evenly lit at the seven moments looked at (ticks 400 to 2800), with no black clumps. On the Washington route no grass is in view at the two moments looked at (ticks 700 and 2000). Its cost is series `s11`.

Series `s8` (row 355, Washington, 12 Vipers, 480 rows, no motion blur): opponents' car parts batched (D, the default) against single parts (B, `GRID_CAR_BATCH=0`). Order D, B, B, D, D, B, B, D; run 5 is left out because the game lost the focus. Every start at 34.9–35.0 °C with thermal status 0.

| Key | FPS | Frame ms | Main ms | Render ms | GPU ms | Opaque / shadow GPU ms |
|---|---|---|---|---|---|---|
| D | 29.3 / 31.2 / 30.8 | 34.1 / 32.1 / 32.4 | 28.7 / 26.2 / 26.8 | 25.2 / 23.8 / 23.5 | 25.0 / 25.1 / 25.2 | 20.5 / 0.9 |
| B | 29.9 / 32.0 / 31.4 / 31.8 | 33.5 / 31.3 / 31.9 / 31.4 | 26.9 / 25.3 / 25.6 / 25.7 | 27.8 / 26.1 / 26.4 / 26.2 | 27.6 / 26.9 / 27.0 / 26.9 | 21.8 / 1.5 |

- All 2,002 parts of the 11 opponents sit in 330 batches, and the log shows distant cars changing to their low-detail levels.
- Batching takes about 2 ms off the GPU and about 2.5 ms off the render thread, and puts about 1 ms on the main thread.
- The main thread sets the frame on this track, so the frame is not faster: batched runs were 0.8 ms slower in the median, which is within the spread of one setup (2 ms).
- It stays on: the wanted look needs the GPU time, and less GPU work means less heat. The extra main-thread work is a target of its own.

Series `s11` and `s14` (Donington, 480 rows, default look): grass off against high, four valid runs each. Two more runs were dropped, because they raced for less than 20 s. Medians without grass: frames of 26.6, 25.0, 24.6 and 24.6 ms, GPU 19.7, 19.5, 19.1 and 18.6 ms. With grass: frames of 26.9, 26.4, 26.1 and 26.4 ms, GPU 20.0, 20.6, 20.7 and 20.1 ms. Grass costs about 1.1 GPU ms, of which 0.8 ms are in the transparent pass (1.8 against 2.6 ms), and about 1.3 ms of frame. One run without grass was as slow as the runs with it, so the frame figure is the less certain one.

Series `s7` (row 525, Washington, 12 Vipers, 480 rows, no motion blur, batched cars): the static car reflections and three cheaper forms of them. Order A, O, K, F, Q, Q, F, K, O, A, K, Q, A, F, O; run 5 (Q) is left out because the game lost the focus. Every start at 34.8–35.0 °C with thermal status 0.

| Key | Reflections | Frame ms | GPU ms | Transparent GPU ms |
|---|---|---|---|---|
| A | none | 32.3 / 32.3 / 32.7 | 26.0 / 25.1 / 26.0 | 1.4 / 1.4 / 1.3 |
| O | all cars | 32.6 / 34.1 / 32.8 | 27.3 / 27.3 / 27.2 | 3.8 / 3.8 / 3.8 |
| K | opponents only within 40 m | 32.6 / 32.6 / 34.2 | 27.6 / 27.0 / 29.9 | 3.5 / 3.5 / 3.7 |
| F | without the sun shadow look-up | 33.0 / 32.8 / 32.7 | 27.0 / 27.2 / 27.3 | 3.7 / 3.8 / 3.8 |
| Q | K and F together | 32.5 / 33.0 | 26.8 / 27.2 | 3.5 / 3.5 |

- With batched cars the reflections cost about 1.3 GPU ms, 2 ms of render thread and about 0.5 ms of frame in the median, which is inside the spread. Before batching they cost 3.3 ms of frame (`s5`).
- None of the cheaper forms made the frame faster, and they saved at most about 0.5 GPU ms. Their code was removed.

Series `look540w`, `look540w2` (Washington, 12 Vipers) and `look540d`, `look540d2` (Donington, 12 Lacetti), 23 December: the whole wanted look at 1200×540 with motion blur and batched cars, 130 s, every start at 34.9–36.6 °C with thermal status 0. Order on Washington D, M, N, N, M, D, D, M, N and later D, M, N; on Donington D, M and later N, N, M, D, D, M, N. Three runs that lost the focus were left out. The last N on Washington is run `gsr2w-07-X`, the same setup.

| Key | Setup | Track | FPS | Frame ms | Main ms | Render ms | GPU ms | Shadow / transparent GPU ms |
|---|---|---|---|---|---|---|---|---|
| D | phone default | Donington | 38.7 / 38.2 / 38.0 | 25.8 / 26.2 / 26.3 | 19.9 / 20.7 / 20.5 | 21.5 / 21.6 / 21.8 | 21.7 / 21.8 / 22.0 | 0.7 / 2.0 |
| M | medium shadows, lamps, static reflections, all far props | Donington | 34.1 / 36.0 / 35.3 | 29.3 / 27.8 / 28.4 | 22.1 / 21.6 / 21.7 | 25.6 / 24.0 / 24.4 | 23.2 / 23.5 / 23.4 | 1.2 / 3.9 |
| N | M with normal shadows and small casters | Donington | 32.8 / 33.1 / 33.0 | 30.5 / 30.3 / 30.3 | 23.0 / 22.8 / 23.1 | 26.5 / 26.5 / 26.5 | 25.6 / 25.7 / 25.5 | 2.9 / 3.9 |
| D | phone default | Washington | 30.5 / 29.9 / 28.4 / 32.0 | 32.8 / 33.5 / 35.2 / 31.2 | 27.6 / 27.5 / 29.1 / 25.2 | 25.9 / 26.8 / 28.0 / 25.4 | 27.4 / 28.3 / 28.4 / 26.6 | 0.9 / 2.0 |
| M | as above | Washington | 26.2 / 23.2 / 28.7 | 38.2 / 43.1 / 34.8 | 30.6 / 31.1 / 27.5 | 32.5 / 37.0 / 29.6 | 31.3 / 32.0 / 30.1 | 2.5 / 4.3 |
| N | as above | Washington | 27.6 / 26.7 / 28.9 / 27.9 | 36.3 / 37.4 / 34.6 / 35.9 | 29.0 / 30.7 / 27.6 / 28.1 | 31.5 / 31.1 / 30.2 / 31.4 | 32.2 / 31.8 / 30.5 / 31.5 | 3.5 / 4.3 |

- On Donington the whole look costs 4 ms of frame with normal shadows and 2 ms with medium ones, and stays above 30 FPS on a phone that is not yet hot. The slowest tenth of the seconds is at 27–28 FPS.
- On Washington the whole look is 1–4 ms over the 33.3 ms of 30 FPS on a cool phone, and there is no reserve for heat: the default alone is at the limit.
- It adds about 4 GPU ms: 2.7 in the transparent pass, where the reflections are drawn (about 260 draws instead of 92), and 1.7–2.8 for the shadows.
- The main thread, the render thread and the GPU all end up near 30 ms, so no single cut brings 30 FPS. The simulation alone takes 12–15 ms of the main thread on this track, against 6–7 ms on Donington.
- Normal shadows cost 1–2 GPU ms more than medium ones. On Donington that is 2 ms of frame. On Washington, where the main thread sets the frame, M and N cannot be told apart.

Series `gsr2d` (Donington) and `gsr2w` (Washington), 23 December: GSR 2 against bilinear at 540 rows, phone default look, DRIG `e28084af0` plus the upscaler. B is bilinear, H an empty history pass with the motion of the world and the cars, G the whole filter. Order B, G, H, H, G, B, B, G, H, H, G, B on Donington and B, G, G, B, B, G on Washington. Starts at 27.9–36.9 °C on Donington and 34.9–35.4 °C on Washington, thermal status 0.

| Key | Track | FPS | Frame ms | Main ms | Render ms | Cost against B |
|---|---|---|---|---|---|---|
| B | Donington | 38.8 / 37.2 / 37.6 / 37.1 | 25.8 / 26.9 / 26.6 / 27.0 | 20.5 / 20.8 / 20.9 / 20.9 | 21.6 / 22.1 / 21.9 / 21.7 | |
| H | Donington | 35.5 / 36.5 / 36.1 / 35.7 | 28.2 / 27.5 / 27.7 / 28.0 | 21.9 / 21.8 / 21.8 / 22.1 | 23.5 / 23.0 / 23.5 / 23.4 | 1.1 ms |
| G | Donington | 34.5 / 35.1 / 35.0 / 34.8 | 29.0 / 28.5 / 28.6 / 28.7 | 22.6 / 22.3 / 22.5 / 22.7 | 24.5 / 23.9 / 24.1 / 24.4 | 1.9 ms |
| B | Washington | 31.2 / 31.9 / 31.6 | 32.1 / 31.4 / 31.7 | 25.7 / 25.3 / 25.7 | 26.4 / 25.7 / 26.0 | |
| G | Washington | 29.8 / 29.1 / 29.1 | 33.6 / 34.3 / 34.3 | 26.8 / 27.5 / 27.1 | 28.3 / 28.9 / 29.0 | 2.6 ms |

- The first B run started at 28 °C and is the fastest; without it the cost on Donington is 1.7 ms.
- `gpu_ms` does not move (22.0 against 22.2 ms on Donington): the GPU marks do not cover the passes that run after the scene is stretched. The frame time is the figure to use.
- About 2 ms appear on the main thread and on the render thread. What they wait for there is not split.
- The whole look together with GSR 2 was not measured.

Series `slabs` and `slabs2`, 23 December, Washington, 12 Vipers, 540 rows, default look: bindless material slabs on the phone's GPU. DRIG `185969a52`, a test build of main `90a0b8d9a`, one APK with developer switches. Order B, U, U, B, B, U, then Q, M, M, Q with two GSR 2 runs between. Starts at 34.9–35.0 °C, thermal status 0.

| Key | Materials with slabs | FPS | Frame ms | GPU ms | Opaque pass, GPU ms |
|---|---|---|---|---|---|
| B | all: F1654 and F1713 | 28.5 / 28.6 / 28.5 | 35.1 / 35.0 / 35.1 | 31.2 / 31.1 / 31.4 | 25.8 / 26.0 / 26.1 |
| U | mapped ornaments only (F1654) | 32.5 / 32.5 / 32.3 | 30.8 / 30.8 / 31.0 | 26.7 / 26.7 / 26.9 | 21.2 / 21.2 / 21.4 |
| Q | all except `Surface` | 32.0 / 31.8 | 31.3 / 31.5 | 27.3 / 27.5 | 21.9 / 22.2 |
| M | none of these types | 33.7 / 33.4 | 29.7 / 30.0 | 25.1 / 25.3 | 19.6 / 19.6 |

- The four types of F1713 cost 4.2 ms of frame and 4.7 ms in the opaque pass. About 85 % of that is `Surface`, the material of the road and much of the scenery (two runs).
- They do save draws on the phone too (15 direct opaque draws instead of 66), but the frame there waits for the GPU.
- Since then a tile-based GPU keeps one bind group per material for these types. M points to about 1 ms more from the mapped ornaments; that is two runs, not three, so they stay as they are (row 621).

### A second phone with a weak GPU

The plan so far aims at one fast phone. A player's Mali-G68 phone (four GPU cores) gives the other end. Medians of 150 race seconds with v0.1.4, Donington, 12 cars, 1160×540, phone default look, thermal status 0:

| Worker | Time per frame | Parts |
|---|---:|---|
| GPU | 80 ms | opaque 64, shadow maps 6.7, post 4.3, transparent 2.2, HUD 1.3, stretch 0.8 |
| Main thread | 61 ms | 36 of it are 4 simulation steps of 9 ms |
| Render thread | 37 ms of CPU time | `r_encode` 14.7, `r_submit` 10.4 |
| **Frame** | **87 ms, 11.5 FPS** | between 7.8 and 14.6 FPS; no single freeze stands out |

- **The race runs in slow motion.** At most 4 steps are run per frame, so below 15.6 FPS a second of play takes longer than a second. Here 46 of 62.5 steps were run, 73 % of the real speed.
- **It is mostly pixels.** After the race the opaque pass draws about a quarter of the objects and still costs 68 ms. On the Adreno 740 fewer rows gained little (row 202); a saving per pixel counts for much more here.
- The first start took 91 s from the choice of the race to the first step, 60 s of it the warm-up of 179 pipelines. No cache existed yet; how fast its second start is, is not known.
- **First goal here: 20 FPS and full game speed.** That needs a frame of at most 50 ms: 30 ms less on the GPU and 11 ms less on the main thread.

One phone and one race: the figures say where to look, not what other Mali phones do.

## 3. What the look costs

Measured in frame time against the phone default, which already contains the Type2 grade and the motion blur. Costs of parts do not add up exactly.

| Part of the wanted look | Cost | Fits? |
|---|---|---|
| Type2 grade, vignette and other post-processing without blur | under 1 GPU ms (`g_post` 0.6–0.7) | yes, on now |
| Motion blur from depth | about 1 ms of frame on Donington, none on Washington (`s6`, `s6d`) | yes, on now |
| Normal lamps, shadows, small casters and reflections together (`W`) | 10 ms of frame, 5 GPU ms | not at 30 FPS yet; split below |
| of these, sun shadows and small casters (`S`) | 5.5 ms of frame, about 3 GPU ms, 130 more draws | the first part to make cheaper |
| the same with medium shadows (`G` in `s5`) | 2.0 ms of frame on Washington instead of 5.1 | the candidate for the default |
| of these, lamps and reflections (`K`) | 3.1 ms of frame, about 2 GPU ms | split on Washington (`s5`): the lamps are free, the reflections cost 3.3 ms before the cars were batched and about 0.5 ms since (`s7`) |
| of these, far props (`D`) | -0.5 ms on Donington, +0.7 ms on Washington | yes: nearly free |
| Crowd edge replay | about 21 GPU ms, 9 ms of render thread | no, stays off |
| Static car reflections | with batched cars about 1.3 GPU ms and no clear frame cost on Washington (`s7`; 3.3 ms of frame before batching, `s5`); **the default profile hides them today, so cars on the phone reflect nothing** | candidate for the default, as they are; the whole look decides |
| Enhanced lighting (sky light, four shadow cascades, AgX) | the preset starts now (row 506), but at 480 rows it runs at 6–8 FPS with about 96 GPU ms, 59 of them in the transparent pass (single picture runs, not pairs) | no; its parts are not split yet, step 7 |

Measured at 540 rows with blur and batched cars (`look540`): **on Donington the whole look fits 30 FPS** on a phone that is not yet hot (33 FPS with normal shadows, 35 with medium ones). **On Washington it does not fit today** (27–29 FPS): it needs 1–4 ms less on the main thread, the render thread and the GPU alike, and more to keep a reserve for heat. No measured step gives 40 FPS with the whole look on either track. The older runs of the whole look (`B` at 29 FPS on Donington, 41.0 ms on Washington) were made at 480 rows, without blur and before batching.

## 4. Steps

Order: first a bench that can be trusted, then the thread that sets the frame, then the look. Every step is a shared mechanism; none is tied to a track or a car.

| # | Step | Expected gain (estimate) | Checked by |
|---|---|---|---|
| 1 | **Trustworthy bench** (rows 504, 505, 497): the preset switch works, a run that quit fails, CPU clock limits are logged and a run in which they move is marked as not comparable, p95, p99 and the worst 100 frames are printed. Still open: a frozen-frame mode | none for the player | a run with `GRID_MOBILE_PRESET=0` logs `mobile_preset=false`; old logs of a quit run fail |
| 2 | **Opponents' car parts batched again** (row 355): the prop limits of the preset hit every opponent part, so nothing was batched and no low-detail level was used | measured (`s8`): 2 GPU ms and 2.5 ms of render thread less, 1 ms of main thread more; no faster frame on Washington, where the main thread is the limit | done; next, the main-thread cost of moving the batches |
| 3 | **Name the render thread's cost**: an APK with span profiles, one run without motion blur and one in the wanted look | decides the order of steps 4 and 5 | the ten largest spans of `r_submit`, `r_bind` and `r_meshes` |
| 4 | **Cut the render thread**: `r_submit` (9 ms without blur), `r_meshes` (4.5 ms), `r_bind` (4 ms). First: one staging copy for the mesh updates, now on by default on the phone. Then: command buffers dropped off the thread (row 480), fewer passes | staging copy: 2 ms measured; the rest 3–6 ms | alternating runs |
| 5 | **Motion blur without a second scene draw** (row 495): the blur now takes the motion of the still world from the depth of the main pass and the camera's last position. Trees and cutout fences count as still world and streak as before in matched desktop pictures of two tracks; the nearest trunks come out a little softer. Cars get none, which is exact for the player's car and an approximation for opponents | **done**: about 1 ms cheaper than the second draw on Donington, no FPS change on Washington (`s6`, `s6d`) | matched phone pictures look nearly the same; `GRID_MOTION_DEPTH=0` is the old way |
| 6 | **Split the normal look**: done (`s3`). Next: lift the far-prop limit (free on Donington, under 1 ms on Washington; this also makes the dithered fade of row 496 moot), lamps back on (free), medium shadows (`s5`). Car reflections back on as they are: batching already took most of their cost (`s7`), so drawing them in the paint pass (row 525) is no longer needed | medium instead of normal shadows: 3 ms measured | three runs per cheaper form on Washington, and matched pictures |
| 7 | **Enhanced on the phone** (row 506): the sky tables in half floats, so the preset starts. Then split its cost: sky lighting, four shadow cascades, SMAA | unknown until it runs | one run per part, then pairs for what stays |
| 8 | **Tile work** (rows 496, 498): hard limit instead of a dithered fade for props, no needless store and load of depth and colour | 1–4 ms GPU | `g_opaque`, `g_transp` |
| 9 | **Shadow filter halves** (`world_tap`, `car_once`): cheaper sun shadow look-ups | 2–5 ms GPU | pictures and a stall count over at least ten runs each, because the full version stalled |
| 10 | **Resolution** (row 202): the floor is now half the screen's rows (540 on the test phone, 480 before) and the controller aims at 35 FPS instead of 60 | none: costs 1.4–1.6 ms of frame (`s9d`, `s9w`) | three pairs on each track: done; the controller at 35 FPS works on Donington, and Washington stays at 540 rows near 30 FPS (`s12`, `s13`) |
| 11 | **Start-up stall** (row 152) and a 15-minute soak on two tracks | the exit check | section 7 |

### A temporal upscaler (row 464)

GSR 2 (`temporal_upscale.rs`) is an option of the Graphics page on phones since [F2204](../log/F2204.md), off by default (Q67). When this was written it was a developer switch, `GRID_UPSCALER=gsr2`. The owner asked to see it (22 December). It keeps 30 FPS on Donington and ends just below on Washington (`gsr2d`, `gsr2w`), so by the rule set for this study the filter was finished for the owner to judge.

How it works here:

1. **Jitter and texture bias.** The camera moves by less than a texel each frame, 32 positions in turn, and textures use one level finer.
2. **Motion without a second scene draw.** The still world takes it from the main pass depth and the last camera. Each car takes it from a box that moves with the car. Car glass writes no depth, so the panes of cars within 40 m are drawn into the motion target; without that the lettering on the glass broke into stripes.
3. **Rolling wheels** take no old colour: their spokes move further than the gap between them in one frame, and old colour turned the rims into dots.
4. **Old colour is limited in brightness and colour differences**, not in red, green and blue. With RGB, white lines beside a blue car took on a teal tint.
5. **Order:** the filter runs after the grade and the motion blur, so the blur still runs at render size, as with bilinear.
6. **A jittered camera keeps the ordinary pipelines** (`JitterKeepsPipelines` in the vendored `bevy_pbr`). Before, the jitter switched off the zero alpha that tells the motion blur what belongs to the still world, so the blur vanished, and it switched off the cheap scenery shaders.

Judged on matched desktop frames of the phone profile, two ticks a frame (tyre smoke at the Washington start, a car passing close on each track): no trails behind smoke, glass or cars; edges, lettering and road lines a little sharper; the blur as with bilinear. A fine dotted fringe is left on some car outlines, visible when looked at closely. Not looked at on the phone's own screen yet.

The owner watched the recording on 23 December: GSR 2 looks better than bilinear, and a little more sharpness is wanted. On 25 December they compared 0, 100 and 200 % in motion and chose 100 %.

**Sharpness.** GSR 2 has no such parameter of its own, so the final stretch does it, after the history is stored: the difference between the mean of the nearest pixels and of those 2.5 pixels away is added, less at strong edges and never past the brightness around the pixel. Single pixels do not count, because moving edges keep a pattern of them. It is on whenever GSR 2 is on.

Series `gsr2s` (Washington, 12 Vipers, 540 rows, phone default look, build `185969a52`), three alternating runs each, thermal status 0:

| Setup | FPS | Frame ms | GPU ms |
|---|---|---:|---:|
| Bilinear | 28.7 / 28.6 / 28.9 | 34.8 | 31.3 |
| GSR 2 | 27.2 / 26.9 / 27.0 | 37.0 | 33.8 |
| GSR 2, sharpness 100 % | 26.3 / 26.0 / 26.4 | 38.1 | 34.4 |
| Cheaper history, no sharpness | 26.7 / 26.8 / 26.8 | 37.4 | 33.6 |
| **Cheaper history, sharpness 100 %** (kept) | 26.9 / 26.7 / 27.2 | 37.1 | 33.8 |

The cheaper history holds square roots in 10 bits instead of 16-bit floats and is read with one linear sample instead of five. In 62 matched moving desktop frames of Donington it keeps 2.5 % less detail (a second run of the same setup differs by 0.1 %); side by side the crops look the same.

Still open: savings that pay for it on Washington. It becomes the default once 30 FPS holds there with it. Two passes keep away from a jittered camera and were not needed in the tested profile: the lamp decals (`encoded_lamp_owner.rs`) and the crowd edge replay.

**Which GSR 2** (read in Qualcomm's public repository on 22 December, `sgsr/v2`). The licence is BSD 3-Clause, the same as the GSR 1 already in `LICENSES/`. There are three variants. The two-pass fragment one fits best:

| Variant | Passes | Qualcomm's own time, 630x1400 to 1260x2800, Snapdragon 8 Gen 3 at full GPU clock | Fit |
|---|---|---:|---|
| Two passes, fragment | convert at render size, upscale at screen size | 0.9 ms | No storage textures and no 16-bit or subgroup features; its last output is the next frame's history. No mask for transparent parts |
| Two passes, compute | the same work | 1.8 ms | Writes storage textures |
| Three passes, compute | adds an activate pass | 2.0 ms | The only one with a mask for transparent parts, made from the picture before and after they are drawn, so it needs a copy of the picture |

These times are the vendor's, on a newer GPU at full clock. The fragment variant was ported; its changes are listed at the top of `temporal_upscale.wgsl`.

## 5. Rejected, with the reason

| Idea | Why not |
|---|---|
| The crowd edge replay on the phone | It redraws the opaque scene and costs about 22 GPU ms (`F` against `N`, and F1389) |
| Lazy state tracking in wgpu (`GRID_WGPU_LAZY_TRANSIT`), fewer log lines | No gain in three runs each (`s2`, T and G) |
| Thread pinning, ADPF hints, thermal governor, 120 Hz pacing, pre-rotation | Measured neutral, worse, or refused by the phone ([ANDROID_CPU.md](ANDROID_CPU.md) section 5, [ANDROID_GPU.md](ANDROID_GPU.md) section 10, row 153) |
| The fast shadow filter (`fast`) | 41 instead of 33 FPS on Donington, 8.8 GPU ms less (25 December, three races each). But the present stalls of about 0.4 s that ended it in F997 are back, 13 in 569 s, and shadow edges of buildings turn into steps. Its half for the car's own shadow (`car_once`) gives 37 FPS and looks the same: the phone's default since [F1822](../log/F1822.md) |
| FSR 1 (EASU and RCAS) instead of the bilinear stretch | 2.5 GPU ms and 2.6 ms of frame in every run, and in still pictures hard to tell from bilinear (`s10`). The owner sees no fault in either bilinear or GSR 1, so the cheaper bilinear is the default and GSR 1 stays a switch |
| Cheaper static car reflections: opponents only within 40 m, or no shadow look-up (row 525) | At most about 0.5 GPU ms and no faster frame (`s7`) |
| Size cull of small objects | No gain once warm (F961) |
| Fewer rows than 480 | 44 % fewer pixels gave 12 % less GPU time and no FPS on the hot phone |
| Merging or dropping car parts, freezing the cockpit driver | Owner decision: the damage model and the cockpit driver stay |
| Bindless material slabs (F1713) on a tile-based GPU | 4.2 ms of frame more on Washington (`slabs`); the desktop keeps them |
| Mirrors | Off by default; the view costs about 6.5 GPU ms in the head camera |

## 6. Reproduce

The phone is on USB with debugging allowed. The bench needs our APK installed and the game files imported.

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File tools\android_bench.ps1 -NoInstall -Seconds 130 -RenderHeight 480 -MaxTempC 38 -AbortTempC 44 -SetEnv GRID_AUDIO=off
```

- `-PerfTest none` is the phone's default profile. A list such as `-PerfTest full,no_crowd_pairs` adds words on top of it (`perf_test.rs`, `apply_words`).
- `-GameArgs '--graphics enhanced'` passes game options and `-Ini 'graphics.motion_blur=off'` a settings key. `-SetEnv GRID_X=1` sets a developer switch.
- `-SetEnv GRID_UPSCALER=gsr` stretches the 3D scene with GSR 1 instead of bilinear, `gsr2` with GSR 2 (the FSR 1 of `s10` and the empty history pass of `gsr2d` are no longer in the code); the HUD is drawn at screen size in every case.
- Compare in alternating order (A B B A A B) and start each run at 38 °C or less. The game keeps its data: the bench never clears or uninstalls it.
- Per-run table and spread: `py -I tools/phone_profile_summary.py --table LOG`. Thread split: the same script without `--table`.

## 7. Done when

- Three 15-minute races on the hot phone, on at least two tracks, stay at 30 FPS or more in 95 % of the seconds, with no frame group over 50 ms outside the start.
- The picture has the look listed at the top, or the owner has accepted each missing part from a matched pair of pictures.
- No run quits, and the bench would have reported it if one had.

## 8. What is uncertain

- Green dots along the roof pillars and the rear wing were not a phone fault. The livery texture (all ten Lacetti liveries checked, no other car) has a bright green background between its painted pieces, and filtering at the edge of a piece picks it up. With the background changed to magenta in a private copy, the dots turned magenta. The desktop shows the same dots when car reflections are left out; the reflections hide most of them. Three things made them stronger here than in the original: livery filtering in linear light, no 4x anisotropy (the original uses it for this texture, F1195), and the coarser first level on the phone. Now the game fills the unpainted background next to the pieces with the piece's own colour when it loads a car, at every level, and the livery is filtered at 4x. In a matched desktop run of the phone profile the greenish pixels in one crop fell from 1,525 to 694 and the dots along the pillars and wing supports are gone from the picture; the rest of the count was not traced. The phone runs it since 23 December and spends 1.4–1.6 s on it while loading 24 liveries; its picture there has not been looked at yet. The fine lines on the rear window are heater wires in the original glass texture.
- All runs are on one phone, two tracks and two car classes. Other GPUs, above all Mali (GitHub issue 102), may have another order of costs.
- `render_ms` includes waits: `r_submit` lasts as long as the slowest of the parallel encoder finishes. Only step 3 shows what is work and what is waiting.
- The hot-phone factor (20–30 %) comes from November builds. The soak at the end checks it on the final build.
