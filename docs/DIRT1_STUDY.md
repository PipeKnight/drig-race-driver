# DiRT 1 study: track and car formats, and the d3d9 sort-modes DLL

Owner queue Q25 (owner request 2026-12-02). The owner installed Colin McRae: DiRT (2007) at `C:\Program Files (x86)\Codemasters\DiRT` and asked two things:
- whether its tracks and cars could be imported simply, without real rework or complex conversion;
- whether the owner's proxy DLL [PipeKnight/dirt-d3d9-sortmodes](https://github.com/PipeKnight/dirt-d3d9-sortmodes) lets the game start on this PC.

The rules (owner, 2026-11-24 and 2026-12-02):
- DiRT files are studied from the owner's install and never copied into the repository or a release.
- `DiRT.exe` may be run, but only for this DLL check, and only from a mirror; the install stays untouched.
- Evidence stays under ignored `local/dirt1/`.

**Status (2026-12-02, after the study).** The owner removed the DiRT 1 install and the GOG GRID install on 2026-12-02. Their mirrors were deleted ([F1115](../log/F1115.md)), so a retest of either needs a reinstall. Last verified: the release v0.3.1 DLL on GOG GRID and Steam GRID ([F1110](../log/F1110.md)), and the `cpu_cores` fix on DiRT 1 with the tested local build (3.6). Neither release DLL, v0.3.0 or v0.3.1, was ever run on DiRT 1.

Markers: **[O]** is an observation from the files or a run. **[I]** is an interpretation that they do not prove.

## 1. The install [O]

- Retail build, not Steam: `DiRT.exe` version 1.2.0.0, PE timestamp 2008-05-22 (`483580D2`), 8,573,440 bytes.
  - Sections `.text`, `.rdata`, `.data`, `.rsrc` and `.reloc`. There is no `.securom` section.
  - Imports include `d3d9.dll` (`Direct3DCreate9`), `d3dx9_35`, `XINPUT1_3`, `DINPUT8`, `OpenAL32`, `cg`/`cgGL` and `binkw32`. There is no `StrStrIA` import, so GRID's empty-search UTF-8 fix (the DLL's `[compat]` section) has no target in DiRT.
- 14,691 files, 11.19 GB.
- Registry `HKLM\SOFTWARE\WOW6432Node\Codemasters\DIRT`:
  - `PATH_APPLICATION` points to the install;
  - `PATH_CD` is `F:\`, a drive this PC does not have;
  - `FULLSCREEN` 1, `RESOLUTION` 0;
  - `SAVEGAMEDIR` is `C:\Users\Public\Documents\Codemasters\DiRT`.
- The save folder's `hardwaresettings/hardware_settings_config.xml` was written by the owner's first start (2026-12-01). It holds the 8-core thread layout (`workerMap8Core.xml`) and 800x600 full screen.
- The PC has an i7-12700 (12 cores, 20 threads), an RTX 4070 at 2560x1440 165 Hz, an Intel UHD 770 and a Meta virtual monitor. The system code page is 65001 (UTF-8).

## 2. Track and car formats

The survey ran our existing readers (`grid-route-readers survey`, the probe changed for this study) over seven DiRT 1 tracks and four cars. The tracks were Trier, Kielder, Croft, Pikes Peak, Rally Raid 01, Crandon and the super-special stages. The cars were the 205, 555, Pajero and RMX. GRID's `tracks/japan/shibuya` and `cars/350` ran as controls. The results are in `local/dirt1/survey/*.tsv` and `local/dirt1/inv/`.

### 2.1 What the files have in common with GRID [O]

- **Same container.** Meshes and textures are PSSG, and 80 of the 100 DiRT 1 node types also occur in GRID.
  - DiRT 1 has `CG*`/`GL*` shader-program nodes.
  - DiRT 1 has no `TEMPLATE*` or `MATRIXPALETTE*` nodes, which GRID uses for skinned and instanced cars.
- **Same track file names.** Track folders use GRID's file names: `tracksplit.pssg`, `land.pssg`, `objects.pssg`, `objectstextures.pssg`, `trees.pssg`, `sky.pssg`, `grids.pssg`, `ground_cover.pssg` and `ambientcubemap.pssg`.
- **Text XML where GRID has binary XML.** All the XML data is plain text, while GRID's is binary XML. This covers `progress.xml` (exporter 1.2.4, `point_to_point`), `track.ait` (AI XML v2), `track.avt`, `objects.ens`, the ornament and tree attributes, `lighting.xml`, `effects.xml`, trigger instances and the car `.ned`/`.hdm` files.
- **Missing files.** There is no `.jpk`, `.clm`, `.vis` or binary ornament/tree `.bin`.
- **Collision.** Collision is a bare `track.cqtc` in the track root, plus `resetlines.cqtc`. GRID instead packs per-route `.rm` CQTC entries in `track.jpk`.
- **Cars.**
  - Each car has `<car>.csv`, `<car>.ned`, LOD files and `_gr_`/`_tm_` variants of every model.
  - There is no `.ppts`, `_AO`, `_boxes.xml`, `_livery.pssg` or `decals.xml`.
  - A generic `cars/interior/interior.PSSG` and a top-level `interiors/` folder (47 cars) hold the cockpits.

### 2.2 Reader results [O]

| File | Trier | Kielder | Croft | Pikes | Rally raid | Crandon |
|---|---|---|---|---|---|---|
| `tracksplit.pssg` static meshes | 719 | 812 | 116 | ok | 892 | 80 |
| `objects.pssg` instanced objects | 309 draws | ok | ok | bindings fail (duplicate shader input) | ok | ok |
| `land.pssg` | 4 draws | 2 | 1 | 2 | 1 | 3 |
| `sky.pssg` | mesh ok, texture fails (required attribute absent) | same | same | same | same | same |
| `trees.pssg` | mesh fails (non-finite vertex) | … | … | … | … | … |
| `grids.pssg`, `ground_cover.pssg` | unsupported stream format | … | … | … | … | … |
| `track.cqtc` | fails: source exceeds bound | same | fails: unsupported count variant | exceeds bound | exceeds bound | count variant |
| `resetlines.cqtc` | ok | ok | ok | ok | ok | ok |
| XML (`progress`, `.ait`, `.ens`, …) | text, our binary reader refuses | … | … | … | … | … |

Cars:
- `<car>.csv` reads as a table. It has 3 rows (car, `TARMAC`, `OFFROAD`) of 300 to 312 fields. GRID's has 1 row of 361 fields, and `vehicle_properties::read(row, 0x2008)` reads it by position.
- 36 to 42 of each car's PSSG files stop in the schema table at the same place. The exporter gave attribute ID 186 to both `realwidth` and `realheight` of `PNTEXTURESETTINGS`, and our reader refuses duplicate IDs. This hits the textures, liveries and `gen_*` files, and the 555/Pajero/RMX LODs.
- The 205's LOD files have a clean schema. Their tree reads, but our static and object mesh paths refuse the car layout. GRID's own cars fail those two generic paths the same way and load only through the car loader, which this probe did not run.

### 2.3 Verdicts

| Asset | Verdict | Why |
|---|---|---|
| Track mesh and textures | **Small shared adapter** | `tracksplit`, `land` and `objects` already load. The adapter would tolerate the duplicate attribute ID, read the sky texture without the missing attribute, and fix the Pikes duplicate shader input. Trees, grids and ground cover use a stream format we do not read yet. [I] Nothing found needs a rewrite. |
| Route and objects (progress, AI line, placements, triggers, lighting) | **Needs real conversion** | The data is in text XML with DiRT's own schema: point-to-point progress, AI XML v2, `.ens` as XML. Our readers take GRID's binary XML. A text-XML front end is a shared change, but the content differs: rally stages, co-driver calls and no grid starts. Mapping it onto GRID's race model is new work. |
| Collision and surface | **Small shared adapter, if the header is all** | Same CQTC structure (bounds, counts, tags), with two header variants our reader refuses. `resetlines.cqtc` already reads. [I] The surface IDs are DiRT's (gravel, mud, snow…) and need a mapping table like the Dirt 3 one (docs/DIRT3_TRACK_IMPORT.md §5). |
| Car body, wheels, interior | **Needs real conversion** | The schema quirk is small. But GRID's car loader expects `TEMPLATE`/`MATRIXPALETTE` skinning, `_boxes.xml`, `.ppts`, the AO and livery files and binary `.ned` damage, and DiRT 1 has none of them. Cockpits sit in a separate folder layout. |
| Car physics | **Needs real conversion** | The tuning CSV has a different field set and three surface rows. GRID reads it by position, so nothing maps without a field-by-field table. `.hdm`, `Engine.ini` and `Gear.ini` have no GRID counterpart. |

**Overall [I]:** DiRT 1 tracks could be *viewed* in DRIG after about a day of shared reader tolerance work: the duplicate attribute ID, the CQTC header variants and the sky texture. That would go through the same mods overlay as the Dirt 3 probe. A *drivable* import needs a route and AI conversion. DiRT 1 cars need real conversion of both mesh and physics. So none of it is a "simple import". The cheapest useful step is a view-only probe of one stage, like the Shibuya one, which Q25 does not ask for.

## 3. The sort-modes DLL

### 3.1 Build [O]

- Source: the owner's repository at commit `6d28dc82db72d877a959f54382e0648675ec6066` (2026-12-01, "Fix GRID crash when Windows uses the UTF-8 code page"), cloned to `local/dirt1/dll/src`. The fork's later commit `b90aa72` changes only the release workflow and the README, so the tested proxy code is the code of its main branch.
- Built from source, not from a release binary: MSVC 14.44.35207, x86, `cl /O2 /LD /MT /EHsc`, from the existing VS Build Tools at `C:\BuildTools\GRID`.
  - The repository's `d3d9.def` names the MinGW forms of the exports (`Proxy_Direct3DCreate9@4`). MSVC decorates `__stdcall` names with a leading underscore, so the build uses a copy of the file with `_Proxy_…@N`. The exported names (`Direct3DCreate9` and the rest) are the same.
  - Output `d3d9.dll`, SHA-256 `62B3FAD9FC88B979EEF653347C220951094FCBA4B8BFCB5ABB694A75723CBFA5`.
- Settings: the repository's DiRT `d3d9_sortmodes.ini` with `log=1`, so `refresh=60` and no aspect filter.
- **Second build, the release toolchain.** The repository's own `Makefile`, with its pinned 32-bit WinLibs toolchain:
  - toolchain `winlibs-i686-posix-dwarf-gcc-16.2.0-mingw-w64msvcrt-14.0.0-r2.zip`, SHA-256 `f1fab67fbe6ed1b0a390d06db6af8b4f0ca25fceab4f51bac2a88af8b81a93ec`, matching the pinned hash;
  - built with `mingw32-make`, with the repository's `d3d9.def` as is;
  - output `d3d9.dll`, SHA-256 `d9e7ea023dbd8816d03c8c5896bd283469e137194cef8408f3e7a7db570c9604`.

  The script is `local/dirt1/dll/winlibs/get.sh`. The toolchain was deleted after the build; the script downloads it again and checks the hash. Runs B to C used the MSVC build, and runs D and E used the Makefile build. The two builds behaved the same wherever both were run (start, intro, menus).

### 3.2 How it was run [O]

- **A mirror.** `local/dirt1/mirror/DiRT` holds copies of the executable, the DLLs and the small folders, and junctions to the large asset folders (audio, cars, characters, frontend, interiors, tracks, video). The proxy, its ini and the core-count edit go into the mirror only (the edit also goes into the saved config, which is restored). After the last run the check script found the install unchanged: 14,691 files, 0 changed or added. The mirror was then removed, junctions first.
- **The owner's settings.** The save folder `C:\Users\Public\Documents\Codemasters\DiRT` and the `HKLM\…\Codemasters\DIRT` registry key were backed up before the first run. The save folder is restored before and after every run. After all runs the save folder is byte-identical to the backup and a new registry export is identical to the first one; the saved `hardware_settings_config.xml` was rewritten with the same content.
- **Each run** waits for the GPU lock, has a deadline, is muted, and is killed at the deadline. Screenshots cover only the game window, downscaled to 640 px. Crashes come from the Windows Application log (event 1000). Evidence is in `local/dirt1/runs/<run>/`.

### 3.3 Results [O]

| Run | DLL | Core-count edit | Result |
|---|---|---|---|
| A, A2 baseline | none | no | Crash during the intro video, before any menu: `0xC0000005` in `DiRT.exe` at offset `0x00323964`, after 8 to 16 s |
| F | none | yes | Same crash, same offset `0x00323964`, after 14 s |
| B, B2, C | MSVC build | no | Starts, plays the intro, alive at the deadline (60, 75 and 200 s) |
| D | Makefile build | no | Intro, new profile, main menu, Rally World single race (CORR, Chula Vista A), difficulty, service area all work. Choosing **Race** crashes during the load: `0xC0000005` at offset `0x00562470`, 200 s after start |
| E | Makefile build | yes | Same path. The race loads and is driven: lap 1/3, 101 km/h in 2nd gear at 52 s race time. Ended by the harness at 214 s with no crash |

The DLL's log, with `log=1`, shows that it loaded and what it did. It reported `driver reported 232 modes, returning 22 sorted (one refresh rate per resolution)`, from 640x480 to 2560x1440. The harness's own module check is empty in every run: a 64-bit PowerShell cannot list a 32-bit process's modules, so the DLL log is the evidence.

**[I]** The baseline crash is the one the DLL is made for. With the DLL the same intro passes, and without it the crash comes at the same offset with or without the core-count edit. The race-load crash is a second, separate bug: it goes away with the 4-core thread layout alone, on the same DLL build.

### 3.4 Answers for the fork's README

1. **Does DiRT 1 start without the DLL?** No. On this PC (RTX 4070, 232 display modes) it crashes in the intro every time. With `6d28dc8` it starts and reaches the menus. **It reaches a race only with the core-count edit as well.**
2. **UTF-8 code page.** Yes: `HKLM\SYSTEM\CurrentControlSet\Control\Nls\CodePage` has ACP = 65001 and OEMCP = 65001. `empty_search_fix` does not matter for DiRT:
   - `DiRT.exe` imports neither `shlwapi.dll` nor `StrStrIA`;
   - the fix returns early when `shlwapi.dll` is not loaded, and its log line never appears;
   - DiRT ran into the race with the default ini.

   So for DiRT on UTF-8: tested, works, and the fix is not needed.
3. **Core-count edit on this non-Steam retail copy (1.2.0.0).** Needed. On a 12-core/20-thread CPU, DiRT picks the 8-core `threadStrategy`, `workerMap8Core.xml` in both `system/hardware_settings_restrictions.xml` and the saved `hardware_settings_config.xml`. That layout crashes at race load. With the 4-core line (`workerMap4Core.xml`, processors 3/3/3/0/2/3) in both files the race runs. The Steam advice therefore holds for the Codemasters retail install too.
4. **Ini.** The repository's DiRT `d3d9_sortmodes.ini` unchanged except `log=1`: `refresh=60`, `only_aspect` not set (no aspect filter), `empty_search_fix` at its default.

### 3.5 Verdict

**DiRT 1 runs on this PC with the DLL plus the core-count edit.** The DLL alone gets the game into the menus but not into a race. The edit alone does not get past the intro.

### 3.6 Core-count fix moved into the DLL (2026-12-02)

The owner asked for the manual XML edit to become a DLL option. Branch `cpu-cores` of the owner's fork [PipeKnight/dirt-d3d9-sortmodes](https://github.com/PipeKnight/dirt-d3d9-sortmodes/tree/cpu-cores), commit `53aaeed`, merged into main and published as [release v0.3.0](https://github.com/PipeKnight/dirt-d3d9-sortmodes/releases/tag/v0.3.0) on 2026-12-02.

**Where the count comes from [O, Ghidra, throwaway project under `local/dirt1/re/`].** DiRT 1.2.0.0 reads `dwNumberOfProcessors` from its single `GetSystemInfo` import, which has many callers:
- `FUN_009ad1e0` stores it in `DAT_00c8558c`, which the worker setup `FUN_009f0600` uses;
- `FUN_009f0460` sets thread ideal processors and affinity masks with `% count`;
- `FUN_008d0930`, `FUN_00740a20`, `FUN_008beff0`, `FUN_00743ee0`, `FUN_008b23c0` and `FUN_008b76f0` also call it.

The hardware-info writer `FUN_007471c0` writes `cores` (string at `0x00aae4b0`). It halves the count only when `FUN_0070a030` returns true. `FUN_0070a030` is the exe's only `cpuid` site: an old Pentium 4 GenuineIntel Hyper-Threading check, false on current CPUs. The layout rules in `hardware_settings_restrictions.xml` then pick `workerMap8Core.xml` for 8 or more. The exe does not import `GetNativeSystemInfo`. Dump: `local/dirt1/re/cores.txt`.

**Option.** `[compat] cpu_cores=N`, default 0 (off). The DLL patches the exe's `GetSystemInfo` and `GetNativeSystemInfo` imports to report at most N processors, keeping only the lowest N bits of the active processor mask. DiRT's `d3d9_sortmodes.ini` sets 4; GRID's sets 0. With `log=1` the log shows `cpu_cores: wrapped 1 GetSystemInfo and 0 GetNativeSystemInfo import(s), 20 processors reported as 4`.

**Tests.** DLL SHA-256 `6aff77507ae3b0416c3749ca52fdee61bede663a43b8db8f97f95bfc3f07d2b4`, built with WinLibs 16.2.0 r2. Each game ran from a mirror with junctions, muted and under the gpu lock with a deadline, at system code page 65001. Saved settings and registry were backed up and restored. DiRT used the unedited restrictions file.

| Run | Game | Setting | Saved settings at start | Result |
|---|---|---|---|---|
| G2-cores-saved | DiRT 1.2.0.0 | `cpu_cores=4` | owner's 8-core config | Config rewritten to `workerMap4Core.xml`. Race about 70 s, no crash |
| G3-cores-fresh | DiRT 1.2.0.0 | `cpu_cores=4` | none (new profile) | Config written with `workerMap4Core.xml`. Race about 46 s, no crash; stopped when another window took the foreground |
| R2-grid-off | GRID (Steam), `grid-unpacked.exe` | `cpu_cores=0` | owner's | Menus, then a Race Day race at Okutama with a race clock of 3:34, no crash. No `cpu_cores` log line; `empty_search_fix` wrapped at code page 65001 |
| R3-grid-on | GRID | `cpu_cores=4` | owner's | Menus, then the same race with a race clock of 3:58, no crash. Log: `20 processors reported as 4`. 67 threads instead of 83; same 4-core layout |

R1-grid-off (`cpu_cores=0`) ran 348 s without a crash but stayed behind a Windows Firewall prompt, which the owner answered; R2 replaced it. In every run the registry key was unchanged. After the runs, the DiRT install (14,691 files) and the GRID install (22,375 files) checked as unchanged. Evidence: `local/dirt1/runs/G2-cores-saved`, `G3-cores-fresh`, `local/gridmirror/runs/R1-grid-off`, `R2-grid-off`, `R3-grid-on` (result.txt, logs, window shots; not for publication).

**[I]** Capping the reported processor count replaces both halves of the manual edit: DiRT recomputes the layout on each start and overwrites the saved 8-core config. The manual edit stays in the README as the fallback.

### 3.7 GOG version of GRID (2026-12-02)

The owner asked whether the proxy works with the GOG version of GRID. Install `C:\gog games\race driver grid`, `GRID.exe` SHA-256 `40350B08…6DC4`. It runs without Steam, so the original exe was tested as is. The GOG installer points `HKLM\SOFTWARE\WOW6432Node\Codemasters\GRID` (`path_application`) at the GOG folder and shares the save folder `Documents\Codemasters\GRID` with the Steam version.

**The GOG exe is UPX-packed [O].** Sections `UPX0`, `UPX1`, `.rsrc`; timestamp `0x4ACB716B` (Steam: `0x4ACE02BC`); entry `0x00EA7AC0`. Its header import table is the UPX loader's: 26 entries, one function per DLL plus `LoadLibraryA`, `GetProcAddress`, `VirtualProtect`, `VirtualAlloc`, `VirtualFree` and `ExitProcess`. It names `SHLWAPI!StrStrIA` and `d3d9!Direct3DCreate9`, but not `GetSystemInfo`. The Steam `grid.exe` and `grid-unpacked.exe` list 316 imports, including both. No `activeCodePage` in the manifest. Listing: `local/gog/imports_*.txt` (tool `local/gog/run/peimports.py`).

**[I] Why the v0.3.0 fix misses.** The unpacker fills the game's real import table with `GetProcAddress` after the proxy's `DllMain`. `PatchExeImports` walks only the header table, so it patches the loader's `StrStrIA` slot and logs `wrapped 1 StrStrIA import(s)`, but the game calls the real `StrStrIA`. Display-mode sorting is not affected: the game still loads `d3d9.dll` from its folder and calls `Direct3DCreate9` through the proxy.

**Fix (shared, no exe addresses).** Fork branch [`gog-packed`](https://github.com/PipeKnight/dirt-d3d9-sortmodes/tree/gog-packed), commit `db0b53a`, based on main `53aaeed`. Released as [v0.3.1](https://github.com/PipeKnight/dirt-d3d9-sortmodes/releases/tag/v0.3.1) on 2026-12-02 (with the owner's release approval): fork main `6782aeb`, Actions run 46874386981, `d3d9.dll` SHA-256 `8ff2f9ce39b68f8d3fe2f4a2d9982d0d0b0145a77452309486c1b4b40ce1c942`. The DLL also patches the exe's `GetProcAddress` import. When a lookup by name or ordinal returns the real `StrStrIA`, `GetSystemInfo` or `GetNativeSystemInfo`, and that fix is on, the caller gets the wrapper. Log lines with `log=1`: `run-time lookups: wrapped 1 GetProcAddress import(s)` and `run-time lookup of StrStrIA: handed out the wrapper`. Unpacked exes are patched exactly as before. CI: `workflow_dispatch` run 46851846196, **success**.

**Tests.** The release v0.3.0 `d3d9.dll` (SHA-256 `707e47e9cc02722727edc664e05f2b707bb9521345bb349747c128f3262cf7da`) and its two ini files were downloaded from the GitHub release and matched `SHA256SUMS.txt` (audit item L42). New DLL: SHA-256 `8a86c372dec0ad5e1cec0b30562b4b4a78a74d35b6cef2859c203f6d44137748`, WinLibs 16.2.0 r2. Ini: the release `d3d9_sortmodes.grid.ini` with `log=1` (only_aspect=16:9, refresh=60). For the fix-off run, it also had `empty_search_fix=0`. All runs used system code page 65001. Each ran from a mirror with junctions (`local/gog/mirror`, `local/gridmirror/mirror`), muted, under the gpu lock with a deadline. Saved settings and the registry key were backed up and restored, and the game was killed at the end.

| Run | Exe | DLL | `empty_search_fix` | Result |
|---|---|---|---|---|
| GOG1-rel-fix | GOG `GRID.exe` (packed) | release v0.3.0 | 1 | **Fail**: crash `0xC0000005` in `GRID.exe` at offset `0x0080173f`, 5 s after start (process gone at the 10 s check). Mode sorting worked: 232 modes reduced to 4 |
| GOG2-fix-packed | GOG `GRID.exe` | `gog-packed` | 1 | **Pass (startup)**: wrapper handed out by the run-time lookup; alive for the full 900 s, no crash. Behind a Windows Firewall prompt the whole time, so no menu input reached it |
| GOG3-nofix-packed | GOG `GRID.exe` | `gog-packed` | 0 | **Fail as expected** (control): same crash at `0x0080173f`, 20 s after start |
| S1-steam-packedfix | Steam `grid-unpacked.exe` | `gog-packed` | 1 | **Pass (startup)**: import patched as before, `GetProcAddress` wrap installed; alive 600 s, no crash. Behind the same prompt |
| GOG4-fix-race | GOG `GRID.exe` | `gog-packed` | 1 | **Pass**: after the owner answered the prompt, menus, then a Race Day race at Okutama for about 3.5 minutes, no crash; stopped by the stop file at 330 s |
| S2-steam-packedfix-race | Steam `grid-unpacked.exe` | `gog-packed` | 1 | **Pass**: menus, then the same race with a race clock of 3:58, no crash; stopped at 321 s |
| GOG5-rel031-race | GOG `GRID.exe` | release v0.3.1 (CI build) | 1 | **Pass**: wrapper handed out by the run-time lookup; menus, then a race with the race clock at 2:21, no crash; stopped at 227 s |
| S3-steam-rel031 | Steam `grid-unpacked.exe` | release v0.3.1 (CI build) | 1 | **Pass (startup)**: import patched, `GetProcAddress` wrap installed; alive 90 s, no crash |

`0x0080173f` is the GOG build's counterpart of the Steam crash at `0x00801796` (3.6, the fork README): the shutdown path after the empty `StrStrIA` name matches. In every run the registry key was unchanged. After the runs, the GOG install (22,388 files) and the Steam install (22,375 files) checked as unchanged (`mirror.py verify` PASS), and the save folder matched its backup. Evidence (local only, not for publication): `local/gog/runs/GOG1-rel-fix`, `GOG2-fix-packed`, `GOG3-nofix-packed`, `GOG4-fix-race`, `local/gridmirror/runs/S1-steam-packedfix`, `S2-steam-packedfix-race`, `local/gog/runs/GOG5-rel031-race`, `local/gridmirror/runs/S3-steam-rel031` (result.txt, window shots, DLL logs, registry exports), the crash dumps in `local/gog/runs/crashdumps/`, and the release files in `local/gog/release-v0.3.0`.

A Windows Firewall prompt for the GOG mirror's exe (`PickerHost FirewallNotificationDialogServer`, from 11:29) kept the foreground during GOG2 and S1. The owner answered it, and GOG4 and S2 then covered menus and a race.

**[I]** With the `gog-packed` DLL both versions run under code page 65001: GOG through the run-time lookup, Steam through the header import table as before. The CI-built v0.3.1 release DLL itself passed on both versions (GOG5, S3; [F1110](../log/F1110.md)).

### 3.8 Installs removed (2026-12-02)

After the v0.3.1 runs the owner deleted `C:\gog games` (GOG GRID) and removed DiRT 1 (`C:\Program Files (x86)\Codemasters\DiRT`); Dirt 3 stays. The mirrors `local/gog/mirror` and `local/dirt1/mirror` were removed: junctions first with `rmdir`, then the copies. Run folders, backups, DLL builds and the fork clone are kept. GOG support of the proxy was last verified with release v0.3.1 ([F1110](../log/F1110.md)). A GOG or DiRT 1 retest needs a reinstall and a new mirror (`mirror.py` in `local/gog/run` and `local/dirt1/run`).

**[O]** The coordinator found that the owner's GRID save folder `Documents\Codemasters\GRID` vanished at 14:11:20, the second `C:\gog games` was deleted. It was restored from the 09:08 backup. The launchers used here no longer delete that folder or restore a fixed old backup. They snapshot the live folder at run start and put that same state back at the end, file by file ([F1115](../log/F1115.md)).
