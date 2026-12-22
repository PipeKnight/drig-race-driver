<#
.SYNOPSIS
Package the Windows player release: DRIG-vVERSION-windows-x86_64.exe (grid-app without dev-tools),
DRIG-vVERSION-LICENSES.txt (every licence notice in one file), the RecompLauncher zip and SHA256SUMS.txt (docs/SETTINGS.md).

.DESCRIPTION
    powershell -NoProfile -ExecutionPolicy Bypass -File tools\package_desktop.ps1
    powershell -NoProfile -ExecutionPolicy Bypass -File tools\package_desktop.ps1 -NoBuild

Builds `cargo build --release --locked -p grid-app --bin grid-app --no-default-features
--features names,dlaa --target-dir target\player` under the machine-wide build lock (its own target dir, so the player exe
target\player\release\grid-app.exe never replaces the developer build target\release\grid-app.exe;
backlog row 132) with GRID_BUILD_REVISION set to the checkout's revision (12 hex digits,
"-dirty" when the work tree has changes), then writes the release files into the MAIN checkout's
local\release\vVERSION\ (the default -OutDir), whichever worktree runs it. Owner rule of 2026-11-24:
the exe is published directly and the licence notices travel as one plain-text file. Owner rule of
2026-11-30: the release also carries DRIG-vVERSION-windows-x86_64.zip for RecompLauncher, holding the
same exe, recomplauncher.json, notices, nvngx_dlss.dll and DLSS-LICENSE.txt at its top (docs/RECOMPLAUNCHER.md); the bare exe
stays the direct download. The exe embeds what it needs (font, shaders) and reads only the player's
GRID installation. Code and notices only: never game data. Existing files of the same name are replaced.

The default Windows package uses the validated SDK in the main checkout's
local\dlaa\desktop-dlaa.json or -DesktopDlaaConfig ABSOLUTE_PATH. Use -WithoutDlss for a
deliberate SDK-free build. -NoBuild checks the player executable against the last package build.
The standalone executable remains usable without the DLL and does not download one.

SHA256SUMS.txt lists every release file in the folder (.exe, .zip, .apk, .txt notices, .AppImage, .dmg, .gz),
so other platforms can drop theirs there and rerun with -NoBuild.

Prints a verdict line: package=pass exe=... sha256=... notices=... zip=... revision=... recomplauncher=ok|stale
(whether recomplauncher.json names this exe), or package=fail reason=...
#>
param(
    [string]$Version,
    [string]$OutDir,
    [switch]$NoBuild,
    [int]$HoldMinutes = 55,
    [string]$DesktopDlaaConfig,
    [switch]$WithoutDlss
)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot

function Fail([string]$reason) {
    Write-Output "package=fail reason=$reason"
    exit 1
}

if (-not $Version) {
    $line = Select-String -LiteralPath (Join-Path $root 'Cargo.toml') -Pattern '^version = "([^"]+)"' | Select-Object -First 1
    if (-not $line) { Fail 'no workspace version in Cargo.toml' }
    $Version = $line.Matches[0].Groups[1].Value
}
$common = (& git -C $root rev-parse --path-format=absolute --git-common-dir).Trim()
if (-not $OutDir) {
    $OutDir = Join-Path (Split-Path -Parent $common) "local\release\v$Version"
}
$revision = (& git -C $root rev-parse HEAD).Trim().Substring(0, 12)
$dirty = [bool](& git -C $root status --porcelain --untracked-files=no)
if ($dirty) { $revision += '-dirty' }

. (Join-Path $PSScriptRoot 'desktop_dlaa.ps1')
$runtime = $null
# `names`: a player's panic log names the failing system and resource (row 514).
$features = @('--features', 'names')
if ($WithoutDlss) {
    if ($DesktopDlaaConfig) { Fail 'choose -WithoutDlss or -DesktopDlaaConfig' }
} else {
    if (-not $DesktopDlaaConfig) {
        $DesktopDlaaConfig = Join-Path (Split-Path -Parent $common) 'local\dlaa\desktop-dlaa.json'
    }
    if (-not (Test-Path -LiteralPath $DesktopDlaaConfig -PathType Leaf)) {
        Fail 'provide -DesktopDlaaConfig or local/dlaa/desktop-dlaa.json, or use -WithoutDlss for an SDK-free package'
    }
    $runtime = Get-DrigDesktopRuntime $DesktopDlaaConfig
    $features = @('--features', 'names,dlaa')
}

# The player build has its own final folder; intermediates stay in the shared build-dir.
$exe = Join-Path $root 'target\player\release\grid-app.exe'
$receipt = "$exe.package.json"
if (-not $NoBuild) {
    if ($runtime) {
        $env:DLSS_SDK = $runtime.config.sdk_root
        $env:VULKAN_SDK = $runtime.config.vulkan_root
        $env:LIBCLANG_PATH = $runtime.config.libclang_directory
        $env:PATH = $env:LIBCLANG_PATH + ';' + $env:PATH
        $env:BINDGEN_EXTRA_CLANG_ARGS = $runtime.config.bindgen_extra_clang_args
    }
    $env:GRID_BUILD_REVISION = $revision
    $buildLog = Join-Path $env:TEMP "drig-package-build-$PID.log"
    # Windows PowerShell turns a native command's stderr lines into errors; with 'Stop' the first
    # "Compiling ..." line would end the script.
    $ErrorActionPreference = 'Continue'
    & powershell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $root 'tools\build_lock.ps1') -HoldMinutes $HoldMinutes `
        cargo build --release --locked -p grid-app --bin grid-app --no-default-features @features --target-dir (Join-Path $root 'target\player') *> $buildLog
    $code = $LASTEXITCODE
    $ErrorActionPreference = 'Stop'
    if ($code -ne 0) { Fail "build exit=$code log=$buildLog" }
}
if (-not (Test-Path -LiteralPath $exe)) { Fail "missing $exe" }

$exeHash = Get-TaskSha $exe
if ($NoBuild) {
    if (-not (Test-Path -LiteralPath $receipt)) { Fail 'no player build receipt, rerun without -NoBuild' }
    $saved = Get-Content -LiteralPath $receipt -Raw | ConvertFrom-Json
    if ($saved.sha256 -ne $exeHash -or $saved.dlss -ne [bool]$runtime -or $saved.version -ne $Version) {
        Fail 'stale or incompatible player executable, rerun without -NoBuild'
    }
    $revision = $saved.revision
} else {
    @{ revision=$revision; sha256=$exeHash; dlss=[bool]$runtime; version=$Version } |
        ConvertTo-Json | Set-Content -Encoding UTF8 -LiteralPath $receipt
}

New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
$outExe = Join-Path $OutDir "DRIG-v$Version-windows-x86_64.exe"
Copy-Item -LiteralPath $exe -Destination $outExe -Force

# One notices file: the GPL first, then every bundled library and font notice under a heading.
$notices = @(
    @{ Title = "DRIG $Version (revision $revision): GNU General Public License, version 3"; Path = Join-Path $root 'LICENSE' }
)
Get-ChildItem -LiteralPath (Join-Path $root 'LICENSES') -File | Sort-Object Name | ForEach-Object {
    $notices += @{ Title = "Included library notice: $($_.BaseName)"; Path = $_.FullName }
}
$notices += @{ Title = 'Included font: Fira Mono (SIL Open Font License 1.1)'; Path = Join-Path $root 'crates\grid-app\assets\fonts\FiraMono-LICENSE' }
$text = New-Object Text.StringBuilder
foreach ($n in $notices) {
    if (-not (Test-Path -LiteralPath $n.Path)) { Fail "missing notice $($n.Path)" }
    $rule = '=' * 78
    [void]$text.Append("$rule`n$($n.Title)`n$rule`n`n")
    [void]$text.Append(((Get-Content -LiteralPath $n.Path -Raw) -replace "`r`n", "`n").TrimEnd() + "`n`n")
}
$outNotices = Join-Path $OutDir "DRIG-v$Version-LICENSES.txt"
[IO.File]::WriteAllText($outNotices, $text.ToString().Replace("`n", "`r`n"), (New-Object Text.UTF8Encoding($false)))

# Flat archive for Windows players and RecompLauncher (docs/RECOMPLAUNCHER.md).
$manifest = Join-Path $root 'recomplauncher.json'
if (-not (Test-Path -LiteralPath $manifest)) { Fail "missing $manifest" }
$outZip = Join-Path $OutDir "DRIG-v$Version-windows-x86_64.zip"
if (Test-Path -LiteralPath $outZip) { Remove-Item -LiteralPath $outZip -Force }
Add-Type -AssemblyName System.IO.Compression, System.IO.Compression.FileSystem
$zip = [IO.Compression.ZipFile]::Open($outZip, [IO.Compression.ZipArchiveMode]::Create)
try {
    foreach ($f in @($outExe, $manifest, $outNotices)) {
        [void][IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip, $f, (Split-Path -Leaf $f), [IO.Compression.CompressionLevel]::Optimal)
    }
    if ($runtime) {
        if ((Get-TaskSha $runtime.dll_source) -ne $runtime.dll_sha256 -or
            (Get-TaskSha $runtime.config.license_text) -ne $runtime.license_sha256) {
            Fail 'DLSS runtime or notice changed during packaging'
        }
        [void][IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip, $runtime.dll_source, 'nvngx_dlss.dll')
        [void][IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip, $runtime.config.license_text, 'DLSS-LICENSE.txt')
    }
} finally { $zip.Dispose() }

# One APK for players (row 133): only package_android.ps1's DRIG-v<version>-android-arm64.apk.
$stray = @(Get-ChildItem -LiteralPath $OutDir -File -Filter '*.apk' | Where-Object { $_.Name -ne "DRIG-v$Version-android-arm64.apk" })
if ($stray.Count) { Fail "the release folder holds a non-public APK: $(($stray.Name) -join ', '); players get one APK, move it out of $OutDir" }

# SHA256SUMS.txt lists every release file in the folder (other platforms may add theirs).
$sums = Get-ChildItem -LiteralPath $OutDir -File |
    Where-Object { $_.Name -ne 'SHA256SUMS.txt' -and $_.Extension -in '.exe', '.zip', '.apk', '.txt', '.gz', '.AppImage', '.dmg' } |
    Sort-Object Name | ForEach-Object { '{0}  {1}' -f (Get-TaskSha $_.FullName), $_.Name }
[IO.File]::WriteAllText((Join-Path $OutDir 'SHA256SUMS.txt'), (($sums -join "`n") + "`n"), (New-Object Text.UTF8Encoding($false)))
$hash = (Get-TaskSha $outExe)
# recomplauncher.json names this exe in start.program (docs/RECOMPLAUNCHER.md); a stale name
# does not stop the package, it is reported for the release notes.
$launcher = if ((Get-Content -LiteralPath $manifest -Raw).Contains("`"DRIG-v$Version-windows-x86_64.exe`"")) { 'ok' } else { 'stale' }
Write-Output "package=pass exe=$outExe sha256=$hash notices=$outNotices zip=$outZip sums=$(@($sums).Count) revision=$revision recomplauncher=$launcher dlss=$([bool]$runtime)"
