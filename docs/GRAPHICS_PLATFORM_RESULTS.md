# Windows and Android frame-time results (Q63)

What helped, what did not, and which measurements need a quiet PC.

This closes the December 2026 investigation of [PR 118](https://github.com/PipeKnight/drig-race-driver/commit/69f1c8c53cd5c30e517b16d1f6a9286066a2d349)
against [row 490 as requested](https://github.com/PipeKnight/drig-race-driver/blob/70d65a7f1e5dc56cead8bf740a37ac2952b04c71/docs/FIDELITY_BACKLOG.md).
The PR was already in the source tree. The question was which paths actually
ran on each platform and which additional changes justified a default.
The [measurement record](GRAPHICS_ARCHITECTURE.md#windows-and-android-measurement-notes-q63)
contains the individual tables, image checks and failed controls.
The experiments below are findings for a future investigation, not a queue of
new work. **Stable 100 FPS at either 1080p or 1440p was not demonstrated.**

## What changed for a player

These are separate comparisons. Do not add or compound their percentages.

| Already on main before Q63 | Observed result and scope |
| --- | --- |
| [F1604](../log/F1604.md), `72ebc5174`: split encoder work and reduce backing transfers | All eight SMAA pairs improved. Donington 1080p 63.91 → 73.17 FPS, 1440p 58.94 → 64.16. Shibuya 58.25 → 67.02 and 54.61 → 63.67 respectively. |
| [F1611](../log/F1611.md), `5f9918d66`: reuse completed opaque centre colour and depth | Mean of whole-frame GPU medians 9.872 → 9.326 ms. GPU time improved in 8/8 pairs, FPS in only 4/8. |
| [F1619](../log/F1619.md), `543e137f9`: overlap encoder finishing with recording, preserving submission order | SMAA 1080p and 1440p pooled 74.97 → 87.99 FPS; DLAA 1080p 68.34 → 74.95. All 12 pairs faster. Re-aligning by race ticks retained 385/440 seconds and gave mean pair gains of 16.87% and 9.82%. |
| [F1626](../log/F1626.md), `919b70337`: tighter marking bounds | Exclude off-screen transfer bounds before clamping, with a two-pixel margin. Keep the drawn geometry. Shibuya 1440p full-screen transfers 54.33% → 7.03%. |
| F1626: [reject incompatible transmission before drawing](GRAPHICS_AA_COST.md#reject-incompatible-transmission-before-drawing-row-485) | With marking bounds fixed in **both** arms, Shibuya DLAA / DLSS Quality pooled 57.80 → 62.47 FPS (42 matched seconds). Median encode saving 1.15 ms, 40/42 shorter frames. Donington did not reject in either arm. This is not a general 8% gain. |

### Q63: remove the blank cockpit uploads

The shared cockpit renderer now creates the interior ownership mask and
the RGBA8 copy of cabin depth without source pixels. Both passes clear
their outputs before use. This avoids creating, extracting and uploading
large zero arrays when the camera enters the cockpit or returns from
look-back. The change applies to initial 1×1 placeholders and all resizes.
It preserves the formats, sizes, texture usages, depth comparisons,
fallback clears and live mirror. No old pixels are copied on resize.

The [camera-cut study](GRAPHICS_ARCHITECTURE.md#cockpit-target-allocation)
found 32 large CPU image events in 16 controls and none in 16 trials.
The worst of the first nine handoffs fell in 15/16 entries and 16/16
returns, including the later mirror activation. The first handoff's
excess over the settled median fell in all 32 comparisons. Only four
returns and no entries passed full load matching. This supports a
specific hitch fix, not a steady FPS claim. The magnitude needs a quiet
repeat, especially at 1440p.

Across 370 matched screenshot pairs, frame IDs confirmed all 40 first
transitions. The comparison covered SMAA, DLAA and all four DLSS modes
from Quality through Ultra Performance. In the reviewed views, interior
coverage, the mirror and body occlusion looked the same. Separate SMAA
and DLSS Quality runs passed resizing in the cockpit, forced damage and
a pause-menu restart into a second race.

## Windows test design

Frozen release builds based on `919b7033756f`, Rust 1.99.0, Bevy 0.19.1,
wgpu/Naga 29.0.4, Windows 11, i7-12700, RTX 4070, Vulkan 621.47,
DX12 32.0.16.2147. Compare two settings of the **same executable**.
Use BMW 320si, slot 12 of 12, seed 1001, Donington and Istanbul Park
route 0, Enhanced + Type2, muted, automatic no-vsync. Run 2,400 ticks,
measure ticks 500–2350. Start in close chase, change at 180 + 360n,
look back for 60 ticks at 360 + 360n. Record the actual transition,
not the nominal input time. A few diagnostic settings described below
exist only in the experimental builds.

* Leave backend, adapter and car reflection overrides unset for normal
  Vulkan. Verify the original 256 cube, active near receiver, two scheduled
  faces plus the optional facing face, far scenery every frame and sky every
  third frame. Setting `WGPU_BACKEND` selected **static 128** on this PC.
  Keep those runs in their own population. With `dlaa` compiled in, even a
  DX12 request selected Vulkan. Verify the actual adapter, AA and extents.
* Use adjacent ABBA or BAAB runs for each track and mode. Check poses,
  velocities, deformation, damage and detachment. A delayed glass event
  must have the same car, window and state with overlapping presentation
  intervals. Drop unfocused runs. Start after actual activation. Match
  both ends of a second within 15 race ticks, 60–65 ticks/s and corrected
  elapsed time within 250 ms. Never pair by report number alone.
* Limit differences in other CPU use to one logical processor, PDH
  processor performance to 5%, other GPU load to five percentage points.
  Repeat with half those limits. For steady dynamic reflections also
  require near/far differences ≤0.1 views/frame, identical mirror and
  working counts. At cuts retain all compatible sky phases and mirror
  offsets. Report unmatched events rather than relaxing a gate.
* Compare weighted FPS (frames / seconds), `frames - over10`, handoff
  p99 and counts over 25, 33⅓ and 50 ms. Check AB, BA, A/A, B/B and
  how much one second changes the conclusion. For GPU attribution compare
  all four endpoint clocks (graphics within 3%, memory within 1%).
  Count GPU pressure separately: game 3D load and measured GPU interval
  each ≥90% of a frame. Do not select FPS pairs by this outcome.
* A handoff is a swap-chain submission, not display time. PresentMon 2.3.1
  could not start ETW (access denied). Vulkan first-pixel reports were
  incomplete with immediate and FIFO presentation. No display-latency
  claim follows. For pictures, disable interpolation, advance at most one
  tick per frame, match exact eye, rotation, car pose and alpha. Check
  screenshot requests against the first rendered transition ID because
  one tick may be rendered twice. Exclude mismatches after one retry.

## Decisions on the macOS paths

**Daylight reuse (G473): keep the existing eligibility rules.** Compare
`GRID_SKY_CACHE=0` with the default. On automatic Vulkan at 1080p the
40 matched SMAA seconds gained 4.04%; DLSS Quality gained 0.39% over 32
seconds and only 0.02% with stricter matching. Across these runs 0/6,561
frames met 10 ms. Even subtracting encode and submit altogether, render
plus extraction still exceeded 10 ms in 68/72 seconds. The static 1440p
repeat gained 2.32% and 0.99% respectively. With automatic reflection
selection at 1440p, SMAA gained 1.38% and DLSS lost 0.54%; both were
within same-setting variation. Do not infer the cost of
reflections from differences between these series. The moving Le Mans 24
lighting timeline correctly stayed out of both reuse and staging.

**Extra encoder boundaries (G463): keep the F1619 schedule.** One extra
deferred encoder before transparency, before post, or both added the
expected buffers on Vulkan. SMAA combined lost 1.32%; the single changes
reversed with order. All DLSS comparisons reversed with order. One pooled
DLSS p99 improved even though every individual pair got worse. A separate
46,933-handoff trace found one graph submission per frame. An apparent
win in `submit` can just move the wait to acquire. Preserve the existing
history, transparency and optical pass boundaries.

**Staged lighting (G477–G478): insufficient data.** The Windows trial
enabled the stage resource in both worlds and allowed a diffuse copy
destination. Regular refreshes split into two buffers followed by one
on the next frame (11 pairs at Donington, 13 at Istanbul).
This was a combined trial, not an
isolation of the hill predictor. Eight static SMAA 1080p runs, 19 matched
seconds: 68.91 → 69.69 FPS, AB −0.95%, BA +3.01%, strict +1.02% (8 s),
handoff p99 22.76 → 21.72 ms. Only two matched seconds lay wholly in hill
sectors. No four-run match. The old graph timer omitted the filter.
The earlier timestamp was verified in smoke runs only; do not conclude
that spreading a refresh reduced a full frame.

**Mesh streaming (F943): leave `GRID_MESH_STREAM_COPY=1` opt-in on Windows** (the phone has it on by default, [ANDROID_CPU.md](ANDROID_CPU.md)).
Pack aligned eligible ranges into a growing GPU scratch buffer and
record copies, retaining direct writes on misses. Static SMAA 1080p:
167 → 1 writes/frame, 64.38 → 65.35 FPS (36 s), +2.86% AB but +0.36%
BA. Mesh preparation saved 0.27 ms, faster in 28/29 comparisons with
queued bytes within 5%. Below 100, at 100–200 and above 200 writes,
savings were −0.01, 0.26 and 0.42 ms. These are exploratory bins,
not a switch threshold. GPU commitment was 245 MiB higher and private
bytes 213 MiB higher. Similar persistent steps occurred in direct runs
at cockpit entry. A Vulkan allocator block is plausible, not proven;
PDH commitment is not resident VRAM. The graph timer omitted the copies.

**Cockpit and reflection warm-up: keep separate.** A covered cockpit
preview moved all 38 initial cockpit pipeline requests in the automatic
Vulkan traces; reflection specimens moved none. The 12 preview frames
cost 299–445 ms in those traces. Static SMAA untraced loading increased
by a paired median 433 ms. In four pairs the following eight handoffs
summed to 9.11 ms less, but the first improved by just 0.34 ms and its
excess over settled frames worsened by 1.33 ms. Only one entry and no
return had comparable load in the preliminary event check. Four pending
intervals predict eight full refreshes after entry. Moving compilation
under cover removes those refreshes, not the recurring return stall.
Reflection warm-up removed a late dithered glass compilation, yet both
arms lost optical replay at ticks 1703–1706. Forty exact image pairs
included both cracks. Trace the new material binding and routing by
entity before adding more warm-up specimens. Keep the safe fallback.

**Optical and Type2 bind groups: model only.** Creation and argument
preparation cost 30–36 and 116–142 µs per active Vulkan frame. Replaying
IDs offline suggested 8,462/8,494 and 60,862/60,934 possible hits.
This excludes lookup time, retention and invalidation. The optical path
is inactive in DLSS. A future test should use the existing F874 exact
layout, view, sampler, buffer and range identities, keep dynamic offsets
at draw time, cap the two owners at 8 and 32 entries and drop stale
references after inactivity. Count creations, hits, resets and bypasses
in complete 120-frame windows. Require fresh hits after restart. No
accepted cache timing or cache default came from this study.

**Mirror and pipeline specialization: diagnosis only.** Disabling the
mirror changed the image and did not remove the stall. The median of
GPU block means was 0.48 ms, including 0.023 ms for shadows. Skipping empty
mirror cascades with direct light preserved was not timed. In the
cockpit target traces, steady specialization was 0.30/0.38 ms for
SMAA/DLSS, compared with 3.18/2.78 ms between resource flush and graph
start. On reactivation, compare exact `(MeshVertexBufferLayoutRef,
S::Key)` hits before cloning a pipeline against the ordinary returned
IDs; retain the miss path. This fast lookup was not built or validated.

**DX12: correctness before speed.** FXC hit the warm-up cap with pending
pipelines; Restore stacks showed an upscaling wait and eight compilers.
DXC 1.8.2502.11 activated reuse but both arms had severe geometry errors
despite 66 exact poses. G473 gave +0.29% at 1080p and −0.12% at 1440p.
Extra transparency/post/both boundaries gave +3.35/+6.98/−1.33% on
7/9/10 matched seconds; all three worsened p99. One transparency pair
failed the command-count check. Do not rank or ship from these results.
The [readbacks](GRAPHICS_ARCHITECTURE.md#dx12-correctness-controls)
isolate stale indirect slots and inconsistent draw bases. A fixed-length
consumer needs a fixed writer. Separately test applying offsets once to
vertex inputs and mirroring the `ExecuteIndirect` root reset in the CPU
cache. No corrected game build was verified. Check mixed direct/indirect
draws, negative bases, copied structs and helpers, then normal pictures,
damage, return to menu and a second race before doing more timing.

## Xiaomi 13 Ultra: what actually ran

**No new Android default.** On this phone the default race had **no
generated atmospheric probe** to reuse or stage. The crowd was present
and already reused storage. The direct mesh uploader still made many
small writes. The phone measurement below verifies activity and traffic;
it did not pass the conditions for a speed comparison.

### Device and protocol

Xiaomi 13 Ultra, Android 15, Adreno 740, Vulkan. The code-only ARM64
developer APK was built from `919b7033756f` with local counters in
`mesh_stream::upload` and `crowd_billboards::update_cards`, NDK
30.0.16248370, JDK 21.0.12.1, Gradle 9.8.1. APK SHA-256
`949b57553bbc3b2f91d2290f92b1af3e79c07dda27abcde940f80c6a618f86cc`.
Verified the installed `base.apk`, OS and device identity before and
after the run. The later spectator animation changes on main are not
in this APK. Do not mix it with measurements of those changes.

On a clean install the adb transfer failed first at `database/schema.bin`
and then at `anims/cr_camera_flash.pssg`: the list of required directories
was shorter than the file list. `tools/push_android_data.ps1` now creates
the distinct destination parents of all selected items, including traced
files. Data came from the local Steam installation, separately from
the APK. The complete transfer and the race succeeded.

Use the [phone bench](ANDROID_GPU.md) with an explicitly selected APK.
After installing it and providing the files, run the following in
PowerShell with the local diagnostic build:

```powershell
& ./tools/android_bench.ps1 -NoInstall -Apk $apk -PerfTest none `
  -Seconds 180 -Ticks 16000 -RenderHeight 720 -RefreshHz 60 `
  -PressSeconds 0 -SetEnv @('GRID_PATHS=1') -MaxTempC 38 -Out $out
```

The measured run kept the system log buffer intact. The game used
Donington, Lacetti, 11 opponents, grid slot 4, autopilot, close chase,
no camera presses. The timer starts at app launch, not at race start;
16,000 is a tick limit. Baseline, `sky_ibl=false`, lean v4 with
`no_crowd_pairs`, single-schedule switches and the texture mip rule
`,mipskip2_1024+1_0` were observed. Output was 2400×1080 with
1600×720 rendering, not the 1280×720 Windows proxy.

### Direct uploads and retained spectator storage

Exclude 20 seconds after the first driving report. For 120-call counters
drop the first group crossing the boundary and use its timestamp as the
origin. End with the last complete group before the last driving report.
The mesh and card counters each cover 21 complete groups (2,520 calls,
about 121.35 s), independent of the one-second frame reports.

| Counter | Observed on the phone |
| --- | ---: |
| Generated environment maps, maximum | 0 |
| Queued mesh ranges per call, mean | 250.62 |
| Actual queue writes/frame, median of driving reports | 237.5 |
| Queue bytes per call / transfer rate | 733,743 B / 14.53 MiB/s |
| Extra GPU buffer copies / staging scratch | 0 / 0 B |
| Card fills / fills fitting retained capacity / streamed cells per call | 180.18 / 180.18 / 180.18 |
| Padded card vertices per call / peak retained vector capacity | 13,056 / 40 KiB |
| Wall time inside upload / card update, mean per call | 2.057 / 0.975 ms |
| Process RSS median / largest sample / high-water mark | 1,815 / 2,081 / 2,678 MiB |
| Anonymous RSS / swapped memory, medians | 1,401 / 905 MiB |

Queued ranges precede allocation and alignment checks. Count the bytes
passed to queue writes separately from GPU copy commands. Neither
measures DRAM bandwidth. Read `/proc/self/status` once per mesh group;
RSS and swap are process counters, not GPU heap usage. For each visible
card cell compare the four vector capacities before filling with the
final padded length. The retained batch fit every measured fill even
though paired spectator coverage was disabled. This establishes reuse,
not the time saved versus reallocating.

**Why the timing failed.** The app's thermal listener returned status 3
(severe) at startup and in all 147 driving reports. The game governor
level was zero throughout. Battery temperature went from 37.4 to
39.2 °C. With a 60 Hz request the display reported 60 → 120 → 60 →
120 → 60 Hz. The device denied direct GPU clock reads. The 127 reports
after settling had 2,707 frames, 20.77 engine FPS overall (23.49 and
20.29 in the first and last 45 reports). Median reported render time
was 40.76 ms, GPU 38.09 ms, submit 8.40 ms. These intervals overlap.
There were no lost or bad GPU samples or unfocused reports. Neither
the slowdown nor the difference from the [older 44/44 FPS test](../log/F0987.md)
can be attributed to an optimization. The next pre-run check still showed
status 3 at 39.3 °C, so neither the batch nor discard control was started.
Do not use this as a clean baseline.

### What a phone repeat needs

Keep the same APK and profile. Compare direct to
`GRID_MESH_STREAM_COPY=1` first, then independently compare retained
storage to a control resetting `Batch` before each fill
(`GRID_CARD_REUSE=0` in the diagnostic build). `GRID_PATHS` and the
discard control are instrumentation, not public settings. Reverse order
on the same device, keep refresh and actual extents fixed and reject
thermal API errors, changes of preset, OS status or governor level above
zero, gaps ≥1.5 s, and start/end temperature differences above 0.3/1 °C.
Verify both installed APK digests, the same camera and periodic poses,
and compare like race sections using the tick rules above. Record early
and late frame times, memory, scratch high-water mark, queue and copy
bytes. The [Windows proxy](GRAPHICS_ARCHITECTURE.md#mobile-profile-on-windows)
showed one write per frame but 8 MiB of scratch after loading. It cannot
establish a gain on a unified-memory Adreno device.

## Repeat on a quiet PC

Run these comparisons with other builds, captures and heavy desktop work
stopped. Keep the same checks above and publish rejected counts too.
Use the automatic adapter first, then a separately labelled static control.
Do not treat unbuilt experiments as repeats.

| Priority | Repeat independently | What would resolve the uncertainty |
| --- | --- | --- |
| 1 | Cockpit target allocation, original vs no host pixels | Match the entry and return on both tracks and resolutions. Compare the first, worst of 9 and 24, sum of 9 and settled +12…+23. Also record mirror phase, private bytes and GPU commitment. Check that the peak did not move to the next frame. |
| 1 | G473 off/default, SMAA and DLSS Quality, 1080p/1440p | Match reflection workload and GPU clocks. Include the pending-list prefix, graph and combined interval. Repeat with a demonstrably GPU-limited workload if possible. Check 10 ms fraction and p99 separately. |
| 1 | F943 direct/batched, same AA matrix | Compare similar byte totals at low and high write counts, including the first load peak. Capture allocator reports before/after scratch growth and first cockpit. Reject a CPU-only gain offset by copies or memory growth. |
| 1 | G477–G478 whole vs staged, then periodic vs periodic plus prediction | Ensure multiple full steep-sector passes in **both** orders. Measure the worst prefix across source and publication frames, full span, tail, lighting continuity and resets. Include the timeline negative control. |
| 2 | Covered cockpit preview and reflection specimens in separate pairs | Compare identical empty and independently copied populated pipeline caches. Record total load penalty, entry, next eight and return. Check pending requests, routed glass and frame-by-frame fallback. |
| 2 | G463 each split and both, F1619 fixed | Test aggregate `encode + take + submit + acquire` and per-pair tails, including long frames. Repeat DX12 only after visual correctness and successful lifecycle checks. |
| 2 | Earlier F1604, F1611, F1619 and both F1626 changes separately | Use the original controls in the linked logs and the same current executable per pair where possible. Measure cumulative current-build performance separately. Recheck the affected Shibuya path and Donington negative control in both orders. |

For any future cache, specialization or mirror experiment first establish
correctness and a real hit/work count. Only then compare to repeat noise
under the same quiet conditions. For actual display timing require a
complete display-event stream. Android needs a separate thermal and
refresh-controlled repeat; freeing the PC does not cool the phone.
