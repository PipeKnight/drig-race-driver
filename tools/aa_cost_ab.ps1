# Anti-aliasing cost A/B: every AA technique on one dlaa-feature grid-app, as stage split, timing or shots (docs/GRAPHICS_AA_COST.md).
#
# A variant is the [video] anti_aliasing line plus the GRID_AA_PROBE switch (crates/grid-app/src/aa_probe.rs):
# smaa (Ultra, the Enhanced default), smaa-high, smaa-low, fxaa, taa, dlaa, off. Each run is one
# tools/frame_split_smoke.ps1 race (windowed, no vsync, Enhanced, seed 1001) into <OutRoot>\r-<tag>.
#   -Mode passes  GRID_GPU_PASSES=1 per-pass GPU/CPU ms, 2000 ticks per run.
#   -Mode timing  frame_stats only, 2400 ticks per run; -Rep 2 reverses the variant order.
#   -Mode shots   one tick-locked window shot (tick 1500) per variant, 1080p.
# Run timing under tools\build_lock.ps1 -Gpu -Exclusive. DLAA needs an exe built with --features dlaa and
# nvngx_dlss.dll beside it. Summary: py -I tools/aa_cost_summary.py <OutRoot> [glob].
param(
    [ValidateSet('passes', 'timing', 'shots')][string]$Mode = 'passes',
    [Parameter(Mandatory)][string]$Exe,
    [string]$OutRoot = 'local\aa-cost',
    [int]$Rep = 1,
    [string[]]$Tracks = @('race', 'race-shibuya'),
    [string[]]$Resolutions = @('1920x1080', '2560x1440'),
    [string[]]$Variants = @('smaa', 'smaa-high', 'smaa-low', 'fxaa', 'taa', 'dlaa', 'off')
)
$ErrorActionPreference = 'Continue'
Set-Location (Split-Path -Parent $PSScriptRoot)
$env:GRID_SERIES_SEED = '1001'
$V = @{
    'smaa' = @('smaa', ''); 'smaa-high' = @('smaa', 'GRID_AA_PROBE=smaa-high'); 'smaa-low' = @('smaa', 'GRID_AA_PROBE=smaa-low')
    'fxaa' = @('smaa', 'GRID_AA_PROBE=fxaa'); 'taa' = @('taa', ''); 'dlaa' = @('dlaa', ''); 'off' = @('off', '')
}
New-Item -ItemType Directory -Force $OutRoot | Out-Null
function Run($tag, $track, $ticks, $res, $name, $more) {
    $aa, $envs = $V[$name]; $envs = "$envs;$more"
    $out = Join-Path $OutRoot "r-$tag"; if (Test-Path $out) { Remove-Item -Recurse -Force $out }
    $set = @($envs.Split(';') | Where-Object { $_ })
    foreach ($kv in $set) { $k, $v = $kv.Split('=', 2); Set-Item "Env:$k" $v }
    $extra = "window = windowed`nresolution = $res`npresent_mode = auto_no_vsync`nlook = enhanced`nanti_aliasing = $aa"
    $v = powershell -NoProfile -ExecutionPolicy Bypass -File tools\frame_split_smoke.ps1 -Exe $Exe -Settings "settings\$track.ini" -Ticks $ticks -TimeoutSec 600 -RenderHeight native -OutDir $out -Extra $extra
    foreach ($kv in $set) { Remove-Item "Env:$($kv.Split('=')[0])" -ErrorAction SilentlyContinue }
    $log = Join-Path $out 'stdout.log'
    $aaLine = if (Test-Path $log) { (Select-String -Path $log -Pattern '^graphics_aa |^aa_probe applied' | Select-Object -First 2 | ForEach-Object { $_.Line.Substring(0, [Math]::Min(100, $_.Line.Length)) }) -join ' | ' } else { 'no log' }
    "run ${tag}: " + ((($v | Select-String 'frame_split_smoke:|PASS|FAIL' | Select-Object -Last 1).Line) -replace ' timestamps=.*', '') + " || $aaLine"
}
$names = @($Variants | Where-Object { $V.Contains($_) })
if ($Mode -eq 'shots') {
    foreach ($n in $names) { Run "shots~race~$n" 'race' 1520 '1920x1080' $n 'GRID_TICK_INTERPOLATION=0;GRID_MAX_TICKS_PER_FRAME=1;GRID_WINDOW_SHOT_TICKS=1500;GRID_REFL_NEAR_PER_FRAME=0;GRID_REFL_FAR_EVERY=0' }
} else {
    if ($Rep -eq 2) { [array]::Reverse($names) }
    foreach ($res in $Resolutions) { foreach ($t in $Tracks) { foreach ($n in $names) {
        if ($Mode -eq 'passes') { Run "p~$t~$res~$n" $t 2000 $res $n 'GRID_GPU_PASSES=1;GRID_PROFILE_SECONDS=5' }
        else { Run "$t~$res~$n~$Rep" $t 2400 $res $n '' }
    } } }
}
"aa_cost_ab: mode=$Mode runs done; summary: py -I tools/aa_cost_summary.py $OutRoot"
