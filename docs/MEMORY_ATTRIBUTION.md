# Desktop process memory per asset family (backlog row 176)

11 December 2026, Claude Code (F1372). Where the private bytes of a
desktop race go on Le Mans 24, series-gt1 and Istanbul, measured with a tagging allocator
and the Windows heap totals; which part grows during a race and what drives it.

Machine: Intel i7-12700, NVIDIA RTX 4070 (12 GiB), Windows 11, Vulkan, Bevy 0.19.1, release
profile, 1280x800 window, worktree revision 679dc3b05 plus the instrumentation below. Runs are
`tools/frame_split_smoke.ps1`-style AI races (12000 ticks, about 4 minutes; 7200 ticks for the
bisection) under `build_lock.ps1 -Gpu`, with sound effects and speech loaded but the output
muted through `local/mute_grid.ps1`. Evidence: `local/mem176/` in the fervent-edison worktree
(`<label>-<scenario>/stdout.log` holds the `mem_report` lines). The owner's rule (2026-12-08):
desktop RAM up to 6 GB is acceptable, so this is an analysis; a cut is proposed only where it
costs no visible quality and leaves the damage model alone.

## 1. Instrumentation

- `GRID_MEM_REPORT=SECONDS` (development variable, default off) adds a `mem_report` line to
  stdout every SECONDS (30 when the value does not parse or is below 1):
  - `priv_mb`, `ws_mb`: process private bytes and working set;
  - `heap_alloc_mb`, `heap_commit_mb`, `heaps`: allocated and committed bytes of all process
    heaps (`GetProcessHeaps` + `HeapSummary`); commit minus alloc is allocator slack, private
    bytes minus heap commit is everything outside the heaps (driver and GPU-mapped memory,
    `VirtualAlloc` pools, thread stacks, image sections that were written to);
  - `images_cpu`, `image_cpu_mb`, `meshes_cpu`, `mesh_cpu_mb`: Bevy `Image` and `Mesh` assets
    that still keep their CPU copy, and its size;
  - `scene_dds_mb`: the raw DDS bytes the `Car` resource keeps (`textures` + `liveries`).
  On Windows each line stops the whole program while `HeapSummary` walks the heaps: 0.6 s at the
  start of a race, over 1 s after ten minutes (26 December 2026). Do not judge
  frame times in a run with this variable. On Linux it costs nothing.
- Cargo feature `mem-attrib` (off by default; `cargo build --release -p grid-app --features
  mem-attrib`) installs a tagging global allocator (`crates/grid-app/src/mem_report.rs`).
  Every block carries a 16-byte header with the tag of the scope that allocated it; the line
  then adds `tag_<family>_mb` (live bytes per tag), `blocks` and `header_mb`. Scopes:
  - `scene`: `scene_setup::setup` and the scene build in `scene_app` (track geometry, props,
    materials, lights);
  - `track`: track collision and the livery/track data loads;
  - `cars`: `append_car` for the player and every opponent (car meshes, damage parts);
  - `textures`: `texture_upload::image_with_color_space` (DDS decode into Bevy images);
  - `physics`: the driving-simulation block (vehicle models, collision worlds, AI);
  - `audio`: `install_race_audio` (sound banks and streams);
  - `other`: everything else, including Bevy's render world and all per-frame allocations.
  The header costs about 40-50 MB on Le Mans; the plain build shows the same totals within
  run-to-run noise (section 3), so the allocator does not change the picture.

## 2. Attribution while the race loads (t = 10 s, Enhanced look, sound loaded)

| MB | Le Mans 24 | series-gt1 | Istanbul |
|---|---:|---:|---:|
| private bytes | 5339 | 4635 | 4745 |
| working set | 3390 | 2960 | 3005 |
| **Rust heap, live** (`heap_alloc`) | 2503 | 2085 | 1909 |
| &nbsp;&nbsp;other (render world, ECS, per-frame) | 1099 | 869 | 924 |
| &nbsp;&nbsp;scene (track meshes, props, materials) | 398 | 254 | 232 |
| &nbsp;&nbsp;physics | 263 | 336 | 258 |
| &nbsp;&nbsp;audio | 236 | 203 | 159 |
| &nbsp;&nbsp;textures (decoded images) | 174 | 144 | 126 |
| &nbsp;&nbsp;track (collision, track data) | 122 | 95 | 73 |
| &nbsp;&nbsp;cars | 87 | 58 | 14 |
| &nbsp;&nbsp;tag headers | 38 | 39 | 37 |
| &nbsp;&nbsp;untagged (C libraries, driver use of the heap) | 86 | 87 | 86 |
| **allocator slack** (commit − alloc) | 177 | 148 | 151 |
| **outside the heaps** (private − commit) | 2659 | 2402 | 2685 |
| Bevy images with CPU copy (count / MB) | 1130 / 275 | 950 / 231 | 594 / 211 |
| Bevy meshes with CPU copy (count / MB) | 20553 / 270 | 9732 / 159 | 8000 / 138 |
| raw car DDS kept in `Car` | 127 | 94 | 55 |

The Bevy CPU copies and the raw DDS are views of the same heap, not extra rows: the image and
mesh copies sit inside `scene`, `textures`, `cars` and `other`.

## 3. Growth after the race starts

The `t_s` field counts real time since the process started; the Race screen is built at about
11 s, so the first sample is taken while the race scene finishes loading.

| MB | Le Mans 24 | series-gt1 | Istanbul |
|---|---:|---:|---:|
| private bytes, t 10 → end | 5339 → 8546 (t 250) | 4635 → 6472 (t 252) | 4745 → 6019 (t 230) |
| heap alloc, t 10 → end | 2503 → 2945 | 2085 → 2362 | 1909 → 2012 |
| tag `other`, t 10 → end | 1099 → 1566 | 869 → 1169 | 924 → 1060 |
| allocator slack, end | 368 | 243 | 225 |
| outside the heaps, t 10 → end | 2659 → 5233 | 2402 → 3867 | 2685 → 3782 |

All asset tags stay flat (scene even shrinks by 30-40 MB as setup scratch is freed). The rise
is the untagged `other` family on the heap (+100 to +470 MB) and, mostly, memory outside the
heaps (+1.1 to +2.6 GB). It is a ramp, not a leak: on Le Mans private bytes go 5339, 5657,
6768, 7768, 8185, 8425 MB at t 10 to 110 s and then only +120 MB over the next 140 s
(8425 → 8546).

Audio is not a factor: a run without sound banks (`nosound-le-mans-24`) ends at 8455 MB
against 8546 MB with banks loaded; the banks themselves are 159-236 MB of heap (section 2).

## 4. Enhanced against Baseline (plain build, Le Mans 24, silent)

| Run | Look | Private MB, t 10 → end | Heap commit, end | Outside the heaps, end |
|---|---|---:|---:|---:|
| `plain` | Enhanced | 5243 → 8141 (t 150, then DeviceLost) | 3183 | 4958 |
| `gpu-enh` | Enhanced | 6913 → 8181 (t 210) | 3164 | 5017 |
| `q-enh` (GPU otherwise idle) | Enhanced | 6254 → 8249 (t 130) | 3146 | 5103 |
| `baseline` | Baseline | 5127 → 6012 (t 230) | 2913 | 3099 |
| `gpu-base` | Baseline | 5675 → 6022 (t 190) | 2915 | 3107 |
| `q-base` (GPU otherwise idle) | Baseline | 5687 → 5856 (t 110) | 2875 | 2981 |

The Enhanced desktop default (F1233: 4096 shadow maps with four cascades, anisotropy 16, sky
IBL, SSAO, AgX; the log line reports `taa=false`) ends Le Mans 24 at 7.5-8.5 GB of private
bytes; Baseline ends at 5.9-6.0 GB, at the owner's limit. The difference, about 2.1-2.4 GB,
is nearly all outside the heaps (+1.9-2.1 GB); the heap differs by 250-270 MB.

Repeat runs of the same build and flags differ by up to 0.7 GB at the end (7515-8249 MB for
Enhanced), more when another session's grid-app shares the GPU (total VRAM use then reached
10.6-11 of 12 GiB). Compare runs in pairs taken under the same conditions.

The first Enhanced run ended at t = 150 s with `Caught DeviceLost error: Unknown Unexpected
error variant (driver implementation is at fault)` and a wgpu panic (wgpu-core 29.0.4,
`wgpu_core.rs:2253`). Another session's grid-app (5.9 GB private) shared the GPU at the
time. Eleven later Enhanced runs on the same exe (full, or with one feature switched off),
some with the GPU shared the same way, did not reproduce it.

## 5. Which Enhanced feature drives the growth

Enhanced with one feature switched off per run (plain build, Le Mans 24, silent, 7200 ticks):

| Run | Switch | Private MB at end | Against Enhanced in the same session |
|---|---|---:|---:|
| `x-ao` | `--ao off` | 6924 (t 170) | -1.2 to -1.6 GB against 8141-8546 |
| `x-ibl` | `--ibl procedural` | 8537 (t 150) | no saving |
| `x-aa` | `--aa off` | 9184 (t 130) | no saving (+0.6 GB) |
| `x-mat` | `--car-materials legacy` | - | refused: Enhanced requires the layered materials |
| `g-enh` / `g-noao` (GPU shared) | `--ao off` | 7903 / 7066 (t 130) | -837 MB |
| `q-enh` / `q-noao` (GPU idle) | `--ao off` | 8249 / 6581 (t 130) | -1668 MB |
| `w-enh` / `w-noao` (GPU idle, `GRID_ASSET_COUNTS=1`) | `--ao off` | 7515 / 6510 (t 130) | -1005 MB |

SSAO is the single largest Enhanced cost: 0.8-1.7 GB of private bytes on Le Mans 24. The
rest of the Enhanced cost (`q-noao` 6581 against `q-base` 5856, about 0.7 GB) is shared by
the 4096 shadow cascades, sky IBL and the other Enhanced passes.

Where the SSAO memory sits (`w-enh` against `w-noao`, sampled at the end):

| | Enhanced | `--ao off` | Difference |
|---|---:|---:|---:|
| wgpu allocator reserved / allocated (MB) | 1856 / 1343 | 1600 / 1254 | +256 / +89 |
| GPU dedicated / shared usage of the process (MB, Windows `GPU Process Memory`) | 2246 / 439 | 1972 / 375 | +274 / +64 |
| render pipelines | 696 | 623 | +73 |
| buffers / bind groups | 5303 / 3337 | 5128 / 3196 | +175 / +141 |
| heap commit (MB) | 3150 | 3085 | +65 |
| private bytes (MB) | 7515 | 6510 | +1005 |

Only about 0.4 GB of the SSAO cost is visible as GPU allocations (VRAM for the SSAO and
normal-prepass targets) and heap. The remaining 0.4-1.3 GB (depending on the pair) is private memory of the Vulkan
driver outside both the heaps and the wgpu allocator; these counters do not break it down
further. SSAO also adds Bevy's depth and normal prepasses, which draw the opaque scene a
second time (20 553 meshes on Le Mans against 8000 on Istanbul), which fits a cost that
scales with the track's mesh count. That is an interpretation, not a measurement.

## 6. Cut candidates

- SSAO (0.8-1.7 GB on Le Mans): switching it off is a visible change to the Enhanced look
  and is not proposed here. Whether the driver-side part can be reduced without a visible
  change (fewer prepass draws, a cheaper normal source) needs a driver-level breakdown; open
  question for the owner and the graphics owner (section 8).
- Raw car DDS in `Car.textures` (55-127 MB): not removable after setup. `damage_parts.rs`
  (`present`) reads it lazily to upload damage-model images when a part breaks, and
  `car_reflection_overlay.rs` reads it in `prepare_general`. Keeping only the keys the damage
  models use would save a few tens of MB; not worth the risk to the damage model.
- Bevy CPU copies of images (211-276 MB) and meshes (138-274 MB): main-world systems read
  them (material swaps, ground detail, damage meshes); keeping them only in the render world
  would need an audit per reader. Not proposed in this row.
- Allocator slack (150-370 MB) is the normal cost of the Windows heap; no action.

## 7. Comparison with F1190

F1190 (exe CCC3EB6D45D7, before F1233 made Enhanced the default) measured Le Mans 24 at
4268 → 4962 MB. Baseline today starts about 0.9 GB higher (5127 MB); the F1190 evidence
(`local/perf-l03/x6m-*`) no longer exists, so the cause of that difference is not attributed.

## 8. Conclusions and next steps

- Baseline stays at or under the owner's 6 GB on all three tracks; Enhanced, the desktop
  default since F1233, ends Le Mans 24 at 7.5-8.5 GB and series-gt1 at 6.5 GB.
- No cut is made in this row: every family above 300 MB is either a visible feature (SSAO,
  shadows, IBL), needed by the damage model (raw car DDS) or needed by main-world readers
  (CPU copies).
- Owner decision: whether 8.5 GB on the largest track is acceptable for the Enhanced look,
  or whether a driver-level breakdown of the SSAO cost (for example with Nsight Graphics'
  memory view) should be queued.

## 9. Address-space attribution and closure (13 December 2026)

Claude Code, worktree revision cf3d2b764 (release build, unchanged source). Sections 2-5 split
the heaps by tag but left "outside the heaps" (2.4-2.7 GB at t 10 s, most of the later growth)
unexplained. This pass reads the race process from outside with `tools/proc_vmmap.py`: every
committed region grouped by allocation, protection and owner, plus the resident bytes per
region (`QueryWorkingSetEx`) and sampled strings from the largest private allocations. Runs:
9000-tick AI races under `build_lock.ps1 -Gpu`, silent, snapshots at 12/25/45/70/100/140 s
with the GPU Process Memory counters beside them. Evidence: `local/mem176b/` in the
main checkout (`<run>/vm.txt`, `snap-*.json`, `stdout.log`).

Committed / resident MB at t 140 s (resident was not measured in the first three runs):

| Run | private | working set | heap segments | driver arenas | write-combined | other private | images | pipelines |
|---|---|---|---|---|---|---|---|---|
| Le Mans, Enhanced (run 1) | 8074 | 5461 | 2456 | 2047 | 2333 | 1164 | 675 | 693 |
| Le Mans, Enhanced (run 2) | 7849 | 5163 | 2474 / 2390 | 1760 / 1512 | 2367 / 265 | 1172 / 1033 | 684 / 153 | 685 |
| Le Mans, Enhanced, warm pipeline cache | 7976 | 5302 | 2501 / 2417 | 1890 / 1613 | 2350 / 270 | 1159 / 1026 | 684 / 167 | 701 |
| Le Mans, Enhanced, no implicit layers, NVIDIA ICD only | 7640 | 5014 | 2445 / 2362 | 1674 / 1442 | 2344 / 266 | 1119 / 988 | 556 / 146 | 689 |
| Le Mans, Enhanced, `--ao off` | 6873 | 4590 | 2426 / 2347 | 1130 / 1001 | 2111 / 267 | 1133 / 993 | 684 / 172 | 625 |
| Le Mans, Baseline | 6092 | 3915 | 2209 | 713 | 2046 | 1051 | 684 | 418 |
| series-gt1, Enhanced | 5927 | 3949 | 2010 | 1184 | 1766 | 897 | 684 | 622 |

The four classes:

1. **Heap segments** (private allocations reserving exactly 0xFD0000 bytes): the NT heap that
   holds every Rust allocation (the plain build uses the System allocator). This is the
   `heap_commit_mb` of sections 2-3; 97 % resident.
2. **Write-combined regions** (`PAGE_READWRITE|PAGE_WRITECOMBINE`, mostly 32 MiB, some 64 and
   128 MiB): CPU mappings of video-memory allocations. Their total follows the GPU counter
   "dedicated usage" within 50 MB in every run (2294/2333, 1997/2046, 1718/1766). Only
   about 270 MB of them is resident. They are charged to private bytes and the commit charge,
   so private bytes overstate the RAM a race uses by about 2.1-2.4 GB.
3. **Driver arenas** (1 GiB reservations committed step by step, a new one when the last
   fills): about 85 % resident. Their sampled pages hold NVIDIA shader-compiler intermediate
   code (`nv.glv.reconvergence.*`, `nv.glv.accesschain.*`, `llvm.nvvm.*`, LLVM ORC JIT
   symbols, basic-block names) and hash-keyed tables. They are the memory of the Vulkan
   driver's shader compiler (nvoglv64 / nvgpucomp64), not of wgpu or Bevy. Turning off the
   implicit Vulkan layers (RTSS, overlays) and the Intel ICD changes nothing; a warm wgpu
   pipeline cache (24 MB, `status=loaded`) does not shrink them either. They grow with the
   pipeline count: 713 MB at 418 pipelines, 1.1-1.2 GB at about 625, 1.7-2.0 GB at about 690.
   They keep growing slowly after the pipeline count stops (frame 2400), and the growth
   slows down over time (run 2: +1089 MB from 12 to 25 s, +266 by 45 s, +139 by 70 s, +75 by
   100 s, +23 by 140 s). This is the driver's background compilation reaching its high-water mark, not
   a leak.
4. **Other private** (1-4 MB allocations, about 1.1 GB, 88 % resident), DLL images (684 MB
   committed, about 160 MB resident) and mapped files (31 MB).

Conclusions:

- **No leak.** wgpu allocations and object counts stay flat after the warm-up (allocated
  1.41 GB, reserved 1.95 GB from frame 600 to 4800; buffers and bind groups only churn), the
  heaps grow by about 450 MB over the race and level off (section 3), and the arenas follow
  a slowing ramp.
- **RAM in use is the working set**: 5.0-5.5 GB on Le Mans with Enhanced, 3.9 GB with
  Baseline and 3.9 GB on series-gt1. That is within the owner's 6 GB for desktop RAM. The
  7.6-8.1 GB of private bytes includes about 2.3 GB of mapped video memory that is not RAM.
- **What the Enhanced cost is**: the extra pipelines (SSAO and the prepass variants it needs)
  cost driver compiler memory (about 600 MB resident for `--ao off` against on) and about
  250 MB of mapped video memory; the heaps differ little.
- **No fix in this row.** Nothing in DRIG's API use grows without bound. The two levers left
  are separate work: the gate's memory figure (row 280) and the pipeline count (row 281).

The night gate's cap reads `PeakPageFileUsage`, the peak commit charge. That includes the
write-combined mappings, so a race is held to 6144 MB of commit, not 6 GB of RAM. Commit still
matters on this PC (commit about 62 of 64 GiB under parallel builds), so whether the gate should
measure the working set, or both, is a choice for row 280.
