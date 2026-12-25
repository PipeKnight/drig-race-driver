<#
.SYNOPSIS
Build the Windows program for tools/aa_benchmark.py: developer switches, DLAA and DLSS, runtime library beside it (docs/GRAPHICS_AA_BENCHMARK.md).
.DESCRIPTION
Builds the current commit through the build lock and copies the program with nvngx_dlss.dll to
local/aa-benchmark/bin-<revision>. Prints the command that starts the measurement.
#>
param(
    [string]$DesktopDlaaConfig,
    [string]$GameRoot = 'C:\Program Files (x86)\Steam\steamapps\common\Grid',
    [int]$HoldMinutes = 55
)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
. (Join-Path $PSScriptRoot 'desktop_dlaa.ps1')
if (-not $DesktopDlaaConfig) {
    $common = & git -C $root rev-parse --path-format=absolute --git-common-dir
    $DesktopDlaaConfig = Join-Path (Split-Path -Parent $common) 'local\dlaa\desktop-dlaa.json'
}
$runtime = Get-DrigDesktopRuntime $DesktopDlaaConfig
$revision = (& git -C $root rev-parse HEAD).Trim().Substring(0, 12)
if (@(& git -C $root status --porcelain).Count) { $revision += '-dirty' }
$cargo = Get-Command cargo -ErrorAction SilentlyContinue
$cargo = if ($cargo) { $cargo.Source } else { Join-Path $env:USERPROFILE '.cargo\bin\cargo.exe' }
$env:DLSS_SDK = $runtime.config.sdk_root
$env:VULKAN_SDK = $runtime.config.vulkan_root
$env:LIBCLANG_PATH = $runtime.config.libclang_directory
$env:PATH = $env:LIBCLANG_PATH + ';' + (Split-Path -Parent $cargo) + ';' + $env:PATH
$env:BINDGEN_EXTRA_CLANG_ARGS = $runtime.config.bindgen_extra_clang_args
$env:GRID_BUILD_REVISION = $revision
$out = Join-Path $root "local\aa-benchmark\bin-$revision"
New-Item -ItemType Directory -Force -Path $out | Out-Null
$log = Join-Path $out 'build.log'
Push-Location $root
try {
    # cmd does the redirection: PowerShell 5.1 turns cargo's stderr lines into errors.
    & $env:ComSpec /d /s /c "powershell -NoProfile -ExecutionPolicy Bypass -File tools\build_lock.ps1 -HoldMinutes $HoldMinutes `"$cargo`" build --release --locked -p grid-app --bin grid-app --features dlaa,paint-specular > `"$log`" 2>&1"
    if ($LASTEXITCODE -ne 0) { throw "build failed, exit $LASTEXITCODE; see $log" }
    $target = (& $cargo metadata --format-version 1 --no-deps | ConvertFrom-Json).target_directory
} finally { Pop-Location }
Copy-Item -Force -LiteralPath (Join-Path $target 'release\grid-app.exe') -Destination $out
Copy-Item -Force -LiteralPath $runtime.dll_source -Destination (Join-Path $out 'nvngx_dlss.dll')
Copy-Item -Force -LiteralPath $runtime.config.license_text -Destination (Join-Path $out 'DLSS-LICENSE.txt')
$exe = Join-Path $out 'grid-app.exe'
"built $exe sha256=$(Get-TaskSha $exe) revision=$revision features=dlaa,paint-specular"
'start the measurement with:'
"powershell -NoProfile -ExecutionPolicy Bypass -File tools\build_lock.ps1 -Gpu -Exclusive -HoldMinutes 60 py -I tools\aa_benchmark.py --exe `"$exe`" --game-root `"$GameRoot`""
