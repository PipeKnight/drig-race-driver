# Windows GPU triage for Le Mans race startup

Run the same Le Mans event through Vulkan and DX12 on Windows to investigate the race startup failure in [#103](https://github.com/PipeKnight/drig-race-driver/issues/103).

The report uses Steam GRID, DRIG v0.1.1 (`381f39d9d358`), a Radeon RX 9070 and Adrenalin 26.11.2. The Vulkan run exits in `amdvlk64.dll` with `0xc0000005`. The DX12 log records `Present` failing with `0x887A0005` (`DXGI_ERROR_DEVICE_REMOVED`) before the first smoke replay marker and subsequent pipeline errors. The device removal reason and the trigger remain unknown.

An Intel + NVIDIA PC can exercise the same Windows window, graphics backends, track and race startup. If it reproduces the failure at the same stage, we can debug that path locally. A clean run establishes a baseline for that machine. The `amdvlk64.dll` failure needs a Radeon driver, ideally the RX 9070 on the reported driver version.

## First pass on Windows

1. Download the Windows `.exe` files from [v0.1.1](https://github.com/PipeKnight/drig-race-driver/releases/tag/v0.1.1) and [v0.1.2](https://github.com/PipeKnight/drig-race-driver/releases/tag/v0.1.2). Put them in the same folder and open PowerShell there. For the two-version comparison, use the same unmodified Steam GRID installation for both versions.
2. Set `$gridRoot` below to the folder containing `grid.exe`. Record the Windows build (`winver`), GPU model and graphics driver version once. Keep the driver, refresh rate and Windows graphics settings fixed for the first pass. Leave `TdrDelay` at its normal setting.
3. Paste the helper into PowerShell, then run each row separately. In **Race Day**, choose the event from the row, the first Le Mans layout (`tracks/europe/le_mans/route_0`), Dallara Formula 3 (`df3`) and two laps. For Open Wheel, use the same difficulty and grid position in each run. After pressing **Go to Race**, wait for the race to appear, then drive through the start and first corner and exit DRIG to finish the row. If the screen stays black, record how long it lasted and whether the app or the desktop responds before closing or recovering the app.

```powershell
$gridRoot = 'C:\Program Files (x86)\Steam\steamapps\common\Grid'
$drigFolder = (Get-Location).Path
$evidence = Join-Path $drigFolder 'issue-103'

function Invoke-Drig103 {
    param(
        [string] $Version,
        [ValidateSet('vulkan', 'dx12')] [string] $Backend,
        [ValidateSet('solo', 'open-wheel')] [string] $Event,
        [ValidateSet('off', 'high')] [string] $Shadows
    )

    $exe = Join-Path $drigFolder "DRIG-v$Version-windows-x86_64.exe"
    if (-not (Test-Path -LiteralPath $exe -PathType Leaf)) { throw "DRIG executable missing at $exe" }
    if (-not (Test-Path -LiteralPath (Join-Path $gridRoot 'grid.exe') -PathType Leaf)) {
        throw "grid.exe missing at $gridRoot"
    }

    $stamp = [DateTime]::UtcNow.ToString('yyyyMMddTHHmmssfffZ')
    $data = Join-Path $evidence "$Version-$Backend-$Event-$Shadows-$stamp"
    New-Item -ItemType Directory -Path $data -ErrorAction Stop | Out-Null
    Get-FileHash -LiteralPath $exe -Algorithm SHA256 |
        Select-Object -ExpandProperty Hash | Set-Content -LiteralPath (Join-Path $data 'exe-sha256.txt')

    $previousBackend = $env:WGPU_BACKEND
    try {
        $env:WGPU_BACKEND = $Backend
        $arguments = '--game-root "{0}" --data-dir "{1}" --windowed --resolution 1280x800 --render-height native --quality {2}' -f $gridRoot, $data, $Shadows
        Write-Host "Select $Event on Le Mans route_0 with DF3. Evidence folder is $data"
        $run = Start-Process -FilePath $exe -ArgumentList $arguments -WorkingDirectory $drigFolder -Wait -PassThru
        $run.ExitCode | Set-Content -LiteralPath (Join-Path $data 'exit-code.txt')
    } finally {
        $env:WGPU_BACKEND = $previousBackend
    }
}
```

| Scenario | Command | Expected grid |
| --- | --- | --- |
| Vulkan, Open Wheel | `Invoke-Drig103 0.1.1 vulkan open-wheel off` | Player + 11 AI |
| DX12, Open Wheel | `Invoke-Drig103 0.1.1 dx12 open-wheel high` | Player + 11 AI |
| Vulkan, Time Trial | `Invoke-Drig103 0.1.1 vulkan solo off` | Player only |
| DX12, Time Trial | `Invoke-Drig103 0.1.1 dx12 solo high` | Player only |

The Vulkan report had shadows Off and the DX12 report had shadows High. If results differ between backends, repeat the relevant rows with the same shadow setting before attributing the difference to the backend. `--quality off` controls shadows. Repeat the matrix with `0.1.2` in the same session after finishing v0.1.1. If all rows pass, run Open Wheel once more on each backend to check for variation between launches. Each command launches a fresh process with a separate DRIG data folder. The graphics driver's shader cache can survive process restarts.

## What to save

- The run's `playtest/drig-*.log`, the exit code and the observed outcome. Record whether the menu and loading screen drew, the race first became visible, the car moved and the start or first corner completed. For a hang, note the approximate elapsed time and whether you had to end the process.
- In the log, confirm `prototype_build`, the route and car in `drive_event_menu ... event=go`, `renderer adapter=... backend=...`, and `drive_opponents ... count=11` for Open Wheel. The menu event can print `opponents=0` for this series even when the actual field has 11 AI. If the adapter is Intel, choose the high-performance NVIDIA GPU for that executable in Windows Graphics settings and repeat the row. If startup fails before the renderer line, record the backend as requested with selection unconfirmed.
- For a crash or driver reset, save the matching time and event details from **Event Viewer → Windows Logs → Application** and **System**. Record any faulting module, exception code and display-driver reset. Keep the evidence locally, including unredacted logs and any crash dumps.

| Result | Next check |
| --- | --- |
| Both events pass on both backends | Record the NVIDIA baseline. Repeat on Radeon to test the reported AMD path. |
| Only Open Wheel fails | Keep all graphics settings fixed and repeat both events. This narrows the trigger to a difference introduced by the race or its field. |
| Only one backend fails with identical settings | Repeat that row and its matching control on v0.1.2. Compare the first failure and the phase of race startup. |
| DX12 reports device removal again | Builds after v0.1.2 log the removal reason and DRED data themselves; see "If the GPU device is lost" below. [Microsoft DRED guide](https://learn.microsoft.com/en-us/windows/win32/direct3d12/use-dred) |
| Vulkan exits in a driver DLL | Preserve the faulting module, version and exception. Compare the last successful startup marker before trying a driver change on the affected GPU. |

For further pipeline tracing, use a Windows build with `dev-tools` and repeat just the failing row with `GRID_PIPELINE_TRACE=1`. The official release executables disable that feature. Compare the instrumented run to the original run because tracing can change timing.

## If the GPU device is lost (builds after v0.1.2, backlog row 198)

Every build after v0.1.2 reports a lost GPU device by itself, in the normal player build. No
diagnostic build or extra setting is needed.

- **The message.** DRIG ends with exit code 30 instead of crashing. Started from Explorer or a
  shortcut, it shows a message box that names two files. Started from PowerShell, the same text
  goes to the run log as `gpu_loss_message` lines.
- **The report.** `gpu-device-lost.txt` in the data folder (the `--data-dir` of the helper above;
  without it `DRIG-data` next to the program, or `%APPDATA%\GRID Reassembly` when that folder
  cannot be written; [SETTINGS.md](SETTINGS.md) section 2). It holds the time, the revision, the lost backend,
  the GPU and driver, and on DX12 the lines below.
- **The run log.** `playtest/drig-*.log` in the same data folder, the newest one.
- **On DX12 the log and the report contain:**
  - `gpu_removed_reason hresult=0x887A0006 name=DXGI_ERROR_DEVICE_HUNG`, or the reason the driver
    gave;
  - `gpu_dred device_state=...`;
  - `gpu_dred breadcrumbs lists=N unfinished=M`, then for each command list the GPU did not finish,
    the operations around the first one that did not complete (`<- first not completed`);
  - `gpu_dred page_fault ...` with the faulting address and the allocations at that address.

  DRED is switched on before the device is created; DRIG prints `gpu_dred enabled ...` at start.
  This holds for a loss in the menu or on the loading screen as well as in the race.
- **Optional, DX12 debug layer.** With the Windows optional feature "Graphics Tools" installed
  (Settings > System > Optional features), set `$env:WGPU_VALIDATION = '1'` before the run. The
  report then also lists the debug layer's last messages (`gpu_debug_layer ...`). The game runs
  slower, and the first race frames can take several seconds; the window may show "Not
  Responding" for that time (backlog row 340).
- **On Vulkan** (Windows and Linux) the report holds the driver's own fault report
  (`VK_EXT_device_fault`): `gpu_loss_details vulkan description=...`, a line for each address that
  faulted and a line for each code of the vendor. A driver without the extension gives
  `gpu_loss_details none`; `gpu_loss version=1 event=installed vulkan_fault=true` at start says that
  it has it.
- **The next start.** The next start of the same version takes a safer path by itself and logs it
  as a `gpu_recovery` line:
  - if DRIG chose the backend (no `WGPU_BACKEND`), it uses the other backend, when this PC has a GPU
    adapter for it;
  - otherwise (you set `WGPU_BACKEND`, or both backends were lost) it starts with shadows off and
    the Low graphics preset.

  Delete `gpu-device-lost.txt` to go back to the normal choice. A new DRIG version ignores an older
  report.

**A Radeon player who sees the DX12 failure:** run the DX12 Open Wheel row of the matrix above with
the new build, then attach `gpu-device-lost.txt`, the newest `playtest/drig-*.log` of that row's
data folder and `exit-code.txt`. Do not delete the report before copying it: a second run would
start on Vulkan or with safe settings and would not show the failure again.

## Findings (2026-12-07, F1181)

- **Vulkan crash on Radeon, cause found and fixed in the shared path.**
  - naga 29.0.4 declares `@builtin(sample_mask)` in SPIR-V as a scalar `u32`. Vulkan requires a one-element `u32` array (VUID-SampleMask-SampleMask-04359; upstream wgpu issue 7311).
  - DRIG's only user of the built-in is the crowd card shader with `GRID_SOURCE_CARD_COVERAGE` (`crowd_preview.wgsl`). The race compiles that shader as soon as the field is visible.
  - Offline, AMD's own shader compiler (RGA 2.15 `amdllpc`, gfx1201 = RX 9070) crashes on exactly those two of the 493 modules captured from the v0.1.2 race, in `lgc-frag-color-export`. The same modules with the array declaration compile.
  - The vendored `third_party/naga` now writes the array form for every shader. NVIDIA accepted the scalar form, which is why only Radeon crashed.
  - Not yet run on a Radeon.
- **`WGPU_BACKEND=dx12` failed in player builds v0.1.0 to v0.1.2** with `Unable to find a GPU!` on PCs that also have a usable discrete Vulkan GPU, so the DX12 rows above could not run there. Fixed in the same change. On the reporter's PC DX12 was selected anyway, because its Vulkan probe found no top-ranked adapter.
- **`Glass shard points unavailable`** is harmless. Open-cockpit cars such as `df3` ship no glass shard file. The warning is gone.
- **The DX12 `DEVICE_HUNG` is still open.** The coverage shader reaches HLSL as `SV_Coverage` and is a candidate, nothing more. If a Radeon run of the fixed build still hangs on DX12, collect DRED data as described above.
