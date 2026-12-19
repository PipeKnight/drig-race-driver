# Latency matrix: input-to-present latency per stage for [video] frame_latency x fps_limit (row 467, docs/PERFORMANCE.md "Input-to-display latency").
#
# Runs one windowed autopilot race per cell through frame_split_smoke.ps1 with
# GRID_LATENCY_TRACE=1 (crates/grid-app/src/latency_trace.rs), in the order
# given and then reversed (ABBA), so drift over the session falls on every
# cell alike. Each cell sets [video] frame_latency and fps_limit; the present
# mode is the game's default unless -PresentMode sets one for all cells; each
# run's frame_setup line shows the mode and frame latency the window used. Prints per cell the median over its
# runs of the latency_stats windows (all but the first two): p50, p99 and the
# stage means (tick, main, pace, wait, acquire, submit, present), the FPS and
# the log paths. The scan-out after present is not measured (row 468).
# The FPS counter's GPU timestamp markers stay off (GRID_FRAME_GPU=0) so the
# encode and submit stages are what a player gets; -GpuMarkers keeps them on.
# Take the gpu lock for timing runs: tools\build_lock.ps1 -Gpu -Exclusive.
param(
    [string]$Exe = 'target\release\grid-app.exe',
    [string]$Settings = 'settings\race-milan.ini',
    [int]$Ticks = 2500,
    [string]$Cells = '1:off,2:off,1:below_refresh,2:below_refresh',
    [string]$PresentMode = '',
    [switch]$GpuMarkers,
    [string]$OutDir = '',
    [switch]$Once
)
$ErrorActionPreference = 'Stop'
$root = (& git rev-parse --show-toplevel)
Set-Location $root
if (-not $OutDir) { $OutDir = Join-Path 'local\latency-matrix' (Get-Date -Format 'yyyyMMdd-HHmmss') }
New-Item -ItemType Directory -Force $OutDir | Out-Null
$env:GRID_LATENCY_TRACE = '1'; $env:GRID_AUDIO = 'off'; $env:GRID_SERIES_SEED = '1001'
if (-not $GpuMarkers) { $env:GRID_FRAME_GPU = '0' }
$cellList = $Cells.Split(',')
$order = if ($Once) { $cellList } else { $cellList + $cellList[($cellList.Count - 1)..0] }
$runs = @{}
$n = 0
foreach ($cell in $order) {
    $latency, $limit = $cell.Split(':')
    $n += 1
    $out = Join-Path $OutDir ("{0:d2}-lat{1}-{2}" -f $n, $latency, $limit)
    $extra = "window = windowed`nresolution = 1920x1080`nframe_latency = $latency`nfps_limit = $limit`nlook = enhanced"
    if ($PresentMode) { $extra += "`npresent_mode = $PresentMode" }
    $r = & powershell -NoProfile -ExecutionPolicy Bypass -File 'tools\frame_split_smoke.ps1' -Exe $Exe -Settings $Settings -Ticks $Ticks -TimeoutSec 600 -RenderHeight native -OutDir $out -Extra $extra
    $verdict = ($r | Select-String '^frame_split_smoke ' | Select-Object -Last 1).Line
    $fps = ($r | Select-String '^\s+fps=' | Select-Object -First 1).Line
    "run $n $cell : $verdict"
    if ($fps) { "  $($fps.Trim())" }
    if (-not $runs.ContainsKey($cell)) { $runs[$cell] = @() }
    $runs[$cell] += $out
}
py -I 'tools\latency_matrix.py' @($cellList | ForEach-Object { "$_=" + ($runs[$_] -join ';') })
"latency_matrix: logs in $OutDir"
