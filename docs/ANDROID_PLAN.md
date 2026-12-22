# Android performance and look plan

**Status (2026-12-22)** · The phone runs at about 25 FPS in its default profile and at about 20 FPS with normal lamps, shadows and reflections. **The motion blur alone costs about 10 ms per frame**, because it draws the scene a second time; with it off the same phone reaches 35 FPS. A replacement that needs no second draw is written and waits for its phone runs (step 5). With it, 30 FPS on a cool phone is in reach for the default profile. With normal lamps, shadows, reflections and far props, but no blur, a cool phone runs at about 29 FPS: close to 30, but not on a hot phone. On Washington the same setup gives only about 24 FPS, so that track sets the budget. A split of the look there shows a cheaper mix: medium shadows keep more than half of the shadow saving, the lamps are free, and the car reflections, which the phone does not draw at all today, cost 3.3 ms. Nothing measured so far shows a way to 40 FPS with that look. The Enhanced preset has not run on the phone long enough to be measured.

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

- The motion blur costs about 10 ms of frame: 10 ms of render thread, 5 ms of main thread (longer frames also run more simulation steps) and 3.5 GPU ms. Every render-thread part shrinks without it (`r_bind` 7.1 → 3.8, `r_submit` 12.2 → 9.0, `r_encode` 5.1 → 3.5, `r_meshes` 5.5 → 4.5, `r_prepare` 3.5 → 2.4 ms).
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
- Only the main setups were measured on a second track, and no run combined medium shadows, lamps, reflections and far props. The parts add up to about 39 ms on Washington (estimate): 6 ms too much for 30 FPS on a cool phone.

## 3. What the look costs

Measured in frame time against the phone default, which already contains the Type2 grade and the motion blur. Costs of parts do not add up exactly.

| Part of the wanted look | Cost | Fits? |
|---|---|---|
| Type2 grade, vignette and other post-processing without blur | under 1 GPU ms (`g_post` 0.6–0.7) | yes, on now |
| Motion blur as a second scene draw | 10 ms of frame | no; step 5 replaces it |
| Normal lamps, shadows, small casters and reflections together (`W`) | 10 ms of frame, 5 GPU ms | not at 30 FPS yet; split below |
| of these, sun shadows and small casters (`S`) | 5.5 ms of frame, about 3 GPU ms, 130 more draws | the first part to make cheaper |
| the same with medium shadows (`G` in `s5`) | 2.0 ms of frame on Washington instead of 5.1 | the candidate for the default |
| of these, lamps and reflections (`K`) | 3.1 ms of frame, about 2 GPU ms | split on Washington (`s5`): the lamps are free, the reflections cost 3.3 ms |
| of these, far props (`D`) | -0.5 ms on Donington, +0.7 ms on Washington | yes: nearly free |
| Crowd edge replay | about 21 GPU ms, 9 ms of render thread | no, stays off |
| Static car reflections | 3.3 ms of frame, 3.5 GPU ms on Washington; **the default profile hides them today, so cars on the phone reflect nothing** | not yet: cheaper form in step 6 |
| Enhanced lighting (sky light, four shadow cascades, AgX) | not measured; the preset quit at the start (row 506) | open, step 7 |

Measured: the whole look without blur (`B`) runs at about 29 FPS on a cool phone (35.0 ms per frame). It needs about 2 ms less for 30 FPS, plus whatever the new blur costs, and about 9 ms less to keep a reserve for heat. 40 FPS with the whole look needs 10 ms less, and no measured step gives that. On Washington the whole look takes 41.0 ms, 8 ms too much for 30 FPS even on a cool phone.

## 4. Steps

Order: first a bench that can be trusted, then the thread that sets the frame, then the look. Every step is a shared mechanism; none is tied to a track or a car.

| # | Step | Expected gain (estimate) | Checked by |
|---|---|---|---|
| 1 | **Trustworthy bench** (rows 504, 505, 497): the preset switch works, a run that quit fails, CPU clock limits are logged and a run in which they move is marked as not comparable, p95, p99 and the worst 100 frames are printed. Still open: a frozen-frame mode | none for the player | a run with `GRID_MOBILE_PRESET=0` logs `mobile_preset=false`; old logs of a quit run fail |
| 2 | **Opponents' car parts batched again** (row 355): the prop limits of the preset hit every opponent part, so nothing was batched and no low-detail level was used | uncertain: the desktop proxy batched all 1,378–1,385 parts (none before) and drew about a fifth fewer visible parts, but its frame time did not move beyond the noise | three phone pairs, still open |
| 3 | **Name the render thread's cost**: an APK with span profiles, one run without motion blur and one in the wanted look | decides the order of steps 4 and 5 | the ten largest spans of `r_submit`, `r_bind` and `r_meshes` |
| 4 | **Cut the render thread**: `r_submit` (9 ms without blur), `r_meshes` (4.5 ms), `r_bind` (4 ms). First: one staging copy for the mesh updates, now on by default on the phone. Then: command buffers dropped off the thread (row 480), fewer passes | staging copy: 2 ms measured; the rest 3–6 ms | alternating runs |
| 5 | **Motion blur without a second scene draw** (row 495): the blur now takes the motion of the still world from the depth of the main pass and the camera's last position. Trees and cutout fences count as still world and streak as before in matched desktop pictures of two tracks; the nearest trunks come out a little softer. Cars get none, which is exact for the player's car and an approximation for opponents | close to `M`: 8–10 ms of frame | pictures against the old blur, then three phone pairs (`GRID_MOTION_DEPTH=0` is the old way) |
| 6 | **Split the normal look**: done (`s3`). Next: lift the far-prop limit (free on Donington, under 1 ms on Washington; this also makes the dithered fade of row 496 moot), lamps back on (free), medium shadows (`s5`). Then the car reflections without a second draw of the bodywork (row 525) | medium instead of normal shadows: 3 ms measured; reflections in the paint draw: up to 3 ms (estimate) | three runs per cheaper form on Washington, and matched pictures |
| 7 | **Enhanced on the phone** (row 506): the sky tables in half floats, so the preset starts. Then split its cost: sky lighting, four shadow cascades, SMAA | unknown until it runs | one run per part, then pairs for what stays |
| 8 | **Tile work** (rows 496, 498): hard limit instead of a dithered fade for props, no needless store and load of depth and colour | 1–4 ms GPU | `g_opaque`, `g_transp` |
| 9 | **Shadow filter halves** (`world_tap`, `car_once`): cheaper sun shadow look-ups | 2–5 ms GPU | pictures and a stall count over at least ten runs each, because the full version stalled |
| 10 | **Resolution** (row 202): fixed 480 against 540 rows, once the GPU is no longer the limit | none: this step spends time for sharpness | pairs, plus the row target set to a rate the phone can reach |
| 11 | **Start-up stall** (row 152) and a 15-minute soak on two tracks | the exit check | section 7 |

## 5. Rejected, with the reason

| Idea | Why not |
|---|---|
| The crowd edge replay on the phone | It redraws the opaque scene and costs about 22 GPU ms (`F` against `N`, and F1389) |
| Lazy state tracking in wgpu (`GRID_WGPU_LAZY_TRANSIT`), fewer log lines | No gain in three runs each (`s2`, T and G) |
| Thread pinning, ADPF hints, thermal governor, 120 Hz pacing, pre-rotation | Measured neutral, worse, or refused by the phone ([ANDROID_CPU.md](ANDROID_CPU.md) section 5, [ANDROID_GPU.md](ANDROID_GPU.md) section 10, row 153) |
| The fast shadow filter | Saved about 4 GPU ms, but came with present stalls of about 0.4 s and was reverted (F997) |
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
- Compare in alternating order (A B B A A B) and start each run at 38 °C or less. The game keeps its data: the bench never clears or uninstalls it.
- Per-run table and spread: `py -I tools/phone_profile_summary.py --table LOG`. Thread split: the same script without `--table`.

## 7. Done when

- Three 15-minute races on the hot phone, on at least two tracks, stay at 30 FPS or more in 95 % of the seconds, with no frame group over 50 ms outside the start.
- The picture has the look listed at the top, or the owner has accepted each missing part from a matched pair of pictures.
- No run quits, and the bench would have reported it if one had.

## 8. What is uncertain

- All runs are on one phone, two tracks and two car classes. Other GPUs, above all Mali (GitHub issue 102), may have another order of costs.
- `render_ms` includes waits: `r_submit` lasts as long as the slowest of the parallel encoder finishes. Only step 3 shows what is work and what is waiting.
- The hot-phone factor (20–30 %) comes from November builds. The soak at the end checks it on the final build.
