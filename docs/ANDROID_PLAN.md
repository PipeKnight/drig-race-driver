# Android performance and look plan

**Status (2026-12-23)** · The default profile, with motion blur, runs at about 38 FPS on Donington and 30 FPS on Washington at 540 rows on a cool phone. 540 rows, half the screen, is now the least the phone renders. Motion blur costs about 1 ms of frame on Donington and nothing measurable on Washington; the 10 ms in series `s2` belong to the old second scene draw. Static car reflections cost about 0.5 ms of frame since the opponents' cars are batched. On Washington the main thread sets the frame, not the render thread or the GPU. The wanted look (shadows, lamps, reflections, far props) does not hold 30 FPS on Washington at 540 rows: the medians are 23–28 FPS over two valid runs per setup, where the default gets 28–30 (`look540w`). On Donington the one valid run so far gave 34 FPS (`look540d`, unfinished). No soak has been run on this build, so nothing here says yet that a hot phone holds 30 FPS.

Goal (owner, 2026-12-22, Q66 in [OWNER_QUEUE.md](OWNER_QUEUE.md)): a stable 30–40 FPS on a Xiaomi 13 Ultra (Adreno 740) with the look of the Mac build: static car reflections, normal lighting and shadows, the Type2 grade and the other post-processing. No mirror views is fine. Grass may go if it cannot look right.

This file is the working plan. Details stay where they were measured: GPU in [ANDROID_GPU.md](ANDROID_GPU.md), CPU and heat in [ANDROID_CPU.md](ANDROID_CPU.md), ideas from other ports in [ANDROID_OPTIMIZATION_LEADS.md](ANDROID_OPTIMIZATION_LEADS.md).

## 1. How to read the numbers

- One frame at 30 FPS lasts 33.3 ms, at 40 FPS 25.0 ms. Three things run side by side, and the slowest one sets the frame: the main thread (`main_ms`), the render thread (`render_ms`) and the GPU (`gpu_ms`). A cut elsewhere saves heat but no time.
- FPS, `gpu_ms` and the pass times are medians over the race seconds of a run. p10 is the FPS that the slowest tenth of the seconds stays under.
- **The hot phone counts.** In a 15-minute soak the phone throttled after about 2 minutes and GPU time rose by 20–30 % ([ANDROID_CPU.md](ANDROID_CPU.md) section 4). Unless a row says otherwise, the runs below are cool (battery at most 36 °C, thermal status 0). A cool GPU frame must therefore stay near 26 ms to hold 30 FPS hot, and near 20 ms to hold 40.
- Series compare only runs of the same series. The game, not a recording, drives the scene, so two runs never draw the same frames.
- "Expected" means an estimate. Nothing is called a gain before three alternating pairs on the phone.

## 2. Measured runs

Common to all: DRIG `919b7033756f` plus local changes, Donington, 12 Lacetti, autopilot, 1067×480, 60 Hz, sound off, 130 s. Folder names are under `local/android-bench/` on the development PC.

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

Series `look540w` (Washington, 12 Vipers) and `look540d` (Donington, 12 Lacetti), 23 December: the whole wanted look at 1200×540 with motion blur and batched cars, 130 s, every start at 34.9–35.0 °C with thermal status 0. Order D, M, N, N, M, D, D, M, N. **Unfinished:** on Washington one M and one N run broke off because the game lost the focus, and Donington has one valid run each of D and M. The missing runs follow.

| Key | Setup | Washington FPS | Frame ms | Main ms | Render ms | GPU ms | Shadow / opaque / transparent GPU ms | Donington FPS, frame ms, GPU ms (one run) |
|---|---|---|---|---|---|---|---|---|
| D | phone default | 30.5 / 29.9 / 28.4 | 32.8 / 33.5 / 35.2 | 27.6 / 27.5 / 29.1 | 25.9 / 26.8 / 28.0 | 27.4 / 28.3 / 28.4 | 0.9 / 22.4 / 2.0 | 38.7, 25.8, 21.7 |
| M | medium shadows, lamps, static reflections, all far props | 26.2 / 23.2 | 38.2 / 43.1 | 30.6 / 31.1 | 32.5 / 37.0 | 31.3 / 32.0 | 2.6 / 21.9 / 4.7 | 34.1, 29.3, 23.2 |
| N | M with normal shadows and small casters | 27.6 / 26.7 | 36.3 / 37.4 | 29.0 / 30.7 | 31.5 / 31.1 | 32.2 / 31.8 | 3.7 / 21.4 / 4.7 | none yet |

- On Washington the whole look is at least 3 ms over the 33.3 ms of 30 FPS on a cool phone, and there is no reserve for heat: the default alone is at the limit.
- It adds about 4 GPU ms: 2.7 in the transparent pass, where the reflections are drawn (about 260 draws instead of 92), and 1.7–2.8 for the shadows.
- The main thread, the render thread and the GPU all end up near 30 ms, so no single cut brings 30 FPS. The simulation alone takes 12–15 ms of the main thread on this track, against 6–7 ms on Donington.
- Normal shadows cost about 1 GPU ms more than medium ones. The frame does not show it: both N runs were faster than both M runs. Two runs per setup are too few to choose between them.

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

Measured at 540 rows with blur and batched cars (`look540w`, `look540d`): **on Washington the whole look and 30 FPS do not fit together today**, not even on a cool phone. It needs at least 3 ms less on the main thread, the render thread and the GPU alike, and more to keep a reserve for heat. On Donington the look runs at about 34 FPS in the one valid run so far, so 30 FPS fits there while the phone is cool. No measured step gives 40 FPS with the whole look on either track. The older runs of the whole look (`B` at 29 FPS on Donington, 41.0 ms on Washington) were made at 480 rows, without blur and before batching.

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

### A temporal upscaler: what is missing (row 464)

A draft exists, and nothing of it has run on the phone yet. It adds three test modes: an empty history pass at screen size, the same with motion boxes for the cars, and the two-pass fragment filter. Its shaders validate and its unit tests pass; no picture has been judged. The owner wants GSR 2 tried (22 December). It comes before step 8 (rows 496 and 498), in two stages:

- **First the cost:** an empty history pass at screen size and motion vectors for the moving parts, at least three alternating pairs on each test track, plus the licence and the GSR 2 variant that fits wgpu.
- **Then the filter, only if at least one of the two tracks keeps 30 FPS with that cost:** a working GSR 2 behind a switch, and a recording against bilinear with smoke, glass and an opponent passing close in view, where a temporal filter smears. If neither track keeps 30 FPS, the work stops there, and this section says what has to be saved first.

A temporal upscaler could give more detail from the same rows, and needs this on the phone:

1. **Jitter.** The camera jitter and the matching texture bias exist for MetalFX on the Mac (`spatial.rs`). Several of our passes switch themselves off or take another path when the camera is jittered (`crowd_pairs.rs`, `encoded_lamp_owner.rs`, `day_mask.rs`, the `native_*` files); each needs a check under the phone preset.
2. **Motion vectors without a second scene draw.** The stock way draws the opaque scene again, as the old motion blur did (step 5). The still world can take its motion from the main pass depth and the last camera, as the new blur does. Cars and other moving parts need real vectors, drawn for those parts only.
3. **A mask for what has no depth or vector:** smoke, glass, sparks, particles and the blended car reflections. Without it they smear or flicker.
4. **History:** two targets at screen size, and a reset on camera cuts, on a resolution step and after a pause.
5. **The passes in WGSL,** as compute or fragment, working on Adreno, Mali and desktop GPUs.
6. **Order:** upscaling before motion blur and the HUD. The blur and the grade then run at screen size, which costs more than today.

The cost on this phone is unknown. It has to fit beside the wanted shadows and reflections, so measure an empty history pass at screen size before porting anything.

**Which GSR 2** (read in Qualcomm's public repository on 22 December, `sgsr/v2`). The licence is BSD 3-Clause, the same as the GSR 1 already in `LICENSES/`. There are three variants. The two-pass fragment one fits best:

| Variant | Passes | Qualcomm's own time, 630x1400 to 1260x2800, Snapdragon 8 Gen 3 at full GPU clock | Fit |
|---|---|---:|---|
| Two passes, fragment | convert at render size, upscale at screen size | 0.9 ms | No storage textures and no 16-bit or subgroup features; its last output is the next frame's history. No mask for transparent parts |
| Two passes, compute | the same work | 1.8 ms | Writes storage textures |
| Three passes, compute | adds an activate pass | 2.0 ms | The only one with a mask for transparent parts, made from the picture before and after they are drawn, so it needs a copy of the picture |

These times are the vendor's, on a newer GPU at full clock; ours will be higher. The fragment variant needs depth, motion vectors (still pixels are rebuilt from depth and the last camera), the jitter offset, and our reversed depth has to be turned round. Because it has no mask, smoke and glass are its risk, and the comparison recording has to show them.

## 5. Rejected, with the reason

| Idea | Why not |
|---|---|
| The crowd edge replay on the phone | It redraws the opaque scene and costs about 22 GPU ms (`F` against `N`, and F1389) |
| Lazy state tracking in wgpu (`GRID_WGPU_LAZY_TRANSIT`), fewer log lines | No gain in three runs each (`s2`, T and G) |
| Thread pinning, ADPF hints, thermal governor, 120 Hz pacing, pre-rotation | Measured neutral, worse, or refused by the phone ([ANDROID_CPU.md](ANDROID_CPU.md) section 5, [ANDROID_GPU.md](ANDROID_GPU.md) section 10, row 153) |
| The fast shadow filter | Saved about 4 GPU ms, but came with present stalls of about 0.4 s and was reverted (F997) |
| FSR 1 (EASU and RCAS) instead of the bilinear stretch | 2.5 GPU ms and 2.6 ms of frame in every run, and in still pictures hard to tell from bilinear (`s10`). The owner sees no fault in either bilinear or GSR 1, so the cheaper bilinear is the default and GSR 1 stays a switch |
| Cheaper static car reflections: opponents only within 40 m, or no shadow look-up (row 525) | At most about 0.5 GPU ms and no faster frame (`s7`) |
| Size cull of small objects | No gain once warm (F961) |
| Fewer rows than 480 | 44 % fewer pixels gave 12 % less GPU time and no FPS on the hot phone |
| Merging or dropping car parts, freezing the cockpit driver | Owner decision: the damage model and the cockpit driver stay |
| Mirrors | Off by default; the view costs about 6.5 GPU ms in the head camera |

## 6. Reproduce

The phone is on USB with debugging allowed. The bench needs our APK installed and the game files imported.

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File tools\android_bench.ps1 -NoInstall -Seconds 130 -RenderHeight 480 -MaxTempC 38 -AbortTempC 44 -SetEnv GRID_AUDIO=off
```

- `-PerfTest none` is the phone's default profile. A list such as `-PerfTest full,no_crowd_pairs` adds words on top of it (`perf_test.rs`, `apply_words`).
- `-GameArgs '--graphics enhanced'` passes game options and `-Ini 'graphics.motion_blur=off'` a settings key. `-SetEnv GRID_X=1` sets a developer switch.
- `-SetEnv GRID_UPSCALER=gsr` stretches the 3D scene with GSR 1 instead of bilinear (the FSR 1 of `s10` is no longer in the code); the HUD is drawn at screen size in every case.
- Compare in alternating order (A B B A A B) and start each run at 38 °C or less. The game keeps its data: the bench never clears or uninstalls it.
- Per-run table and spread: `py -I tools/phone_profile_summary.py --table LOG`. Thread split: the same script without `--table`.

## 7. Done when

- Three 15-minute races on the hot phone, on at least two tracks, stay at 30 FPS or more in 95 % of the seconds, with no frame group over 50 ms outside the start.
- The picture has the look listed at the top, or the owner has accepted each missing part from a matched pair of pictures.
- No run quits, and the bench would have reported it if one had.

## 8. What is uncertain

- Green dots along the roof pillars and the rear wing were not a phone fault. The livery texture (all ten Lacetti liveries checked, no other car) has a bright green background between its painted pieces, and filtering at the edge of a piece picks it up. With the background changed to magenta in a private copy, the dots turned magenta. The desktop shows the same dots when car reflections are left out; the reflections hide most of them. Three things made them stronger here than in the original: livery filtering in linear light, no 4x anisotropy (the original uses it for this texture, F1195), and the coarser first level on the phone. Now the game fills the unpainted background next to the pieces with the piece's own colour when it loads a car, at every level, and the livery is filtered at 4x. In a matched desktop run of the phone profile the greenish pixels in one crop fell from 1,525 to 694 and the dots along the pillars and wing supports are gone from the picture; the rest of the count was not traced. The phone has not run it yet. The fine lines on the rear window are heater wires in the original glass texture.
- All runs are on one phone, two tracks and two car classes. Other GPUs, above all Mali (GitHub issue 102), may have another order of costs.
- `render_ms` includes waits: `r_submit` lasts as long as the slowest of the parallel encoder finishes. Only step 3 shows what is work and what is waiting.
- The hot-phone factor (20–30 %) comes from November builds. The soak at the end checks it on the final build.
