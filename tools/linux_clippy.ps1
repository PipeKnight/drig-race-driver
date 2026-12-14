# Runs the GitHub Linux CI job's Clippy (`cargo clippy --release --all-targets -- -D warnings`) on
# this checkout's working tree in WSL2, so code that only Windows compiles away (an item used only
# under #[cfg(windows)], F1461) fails before the push instead of on main.
#
#   powershell -NoProfile -ExecutionPolicy Bypass -File tools\linux_clippy.ps1 [-Crates grid-app,...]
#
# 1. copies the tracked and untracked-but-not-ignored files (git ls-files, so uncommitted edits
#    count) into ~/drig-clippy/src on the WSL ext4 filesystem; tar keeps the mtimes, so cargo
#    re-checks only what changed (target: ~/drig-clippy/target, kept between runs);
# 2. runs Clippy there: the workspace, or -p for each of -Crates;
# 3. prints one VERDICT line; the full log goes to -Log (default local\linux-clippy\<time>.log).
# prepush runs it as the linux-clippy step under its build-lock hold (-NoLock); alone it takes the
# build lock itself. Setup of the distribution: docs/LINUX.md (Rust from
# rust-toolchain.toml via rustup, apt pkg-config libasound2-dev libudev-dev libwayland-dev
# libxkbcommon-dev). Exit 0 pass, 1 Clippy failed, 2 setup missing (no WSL, distro or cargo).
param(
    [string[]]$Crates = @(),
    [string]$Distro = 'Ubuntu-24.04',
    [string]$Log = '',
    [int]$HoldMinutes = 30,
    [switch]$NoLock
)
$ErrorActionPreference = 'Stop'

function ConvertTo-WslPath([string]$Path) {
    $full = [System.IO.Path]::GetFullPath($Path)
    if ($full -notmatch '^([A-Za-z]):\\(.*)$') { throw "not a drive path: $full" }
    return '/mnt/' + $Matches[1].ToLower() + '/' + ($Matches[2] -replace '\\', '/')
}

$repo = Split-Path -Parent $PSScriptRoot
if (-not $Log) {
    $dir = Join-Path $repo 'local\linux-clippy'
    New-Item -ItemType Directory -Force $dir | Out-Null
    $Log = Join-Path $dir ((Get-Date -Format 'yyyyMMdd-HHmmss') + '.log')
}
if (-not (Get-Command wsl.exe -ErrorAction SilentlyContinue)) { Write-Host 'VERDICT skip: no wsl.exe'; exit 2 }
$distros = (& wsl.exe -l -q 2>$null) -join "`n" -replace "`0", ''
if ($distros -notmatch "(?m)^\s*$([regex]::Escape($Distro))\s*$") { Write-Host "VERDICT skip: no WSL distribution $Distro"; exit 2 }
# powershell -File passes "a,b" as one string: split it.
$Crates = @($Crates | ForEach-Object { $_ -split ',' } | Where-Object { $_ })
foreach ($c in $Crates) { if ($c -notmatch '^[A-Za-z0-9_-]+$') { throw "bad crate name: $c" } }
$scope = if ($Crates.Count) { ($Crates | ForEach-Object { "-p $_" }) -join ' ' } else { '--workspace' }

# The file list is made on the Windows side: a worktree's .git points at a Windows path that
# Linux git cannot open.
$list = Join-Path ([System.IO.Path]::GetTempPath()) "drig-linux-clippy-$PID.lst"
$files = git -C $repo ls-files --cached --others --exclude-standard
if ($LASTEXITCODE -ne 0) { throw 'git ls-files failed' }
# A tracked file deleted in the working tree is still listed by --cached; tar must not miss it.
$files = $files | Where-Object { Test-Path -LiteralPath (Join-Path $repo $_) -PathType Leaf }
[System.IO.File]::WriteAllText($list, ($files -join "`n") + "`n", (New-Object System.Text.UTF8Encoding $false))
$repoWsl = ConvertTo-WslPath $repo
$listWsl = ConvertTo-WslPath $list
$logWsl = ConvertTo-WslPath $Log
foreach ($p in @($repoWsl, $listWsl, $logWsl)) { if ($p -match "['\s]") { throw "path with a quote or space is not supported: $p" } }
$lines = @(
    'set -uo pipefail',
    '[ -f ~/.cargo/env ] && . ~/.cargo/env',
    "exec >'$logWsl' 2>&1",
    'command -v cargo >/dev/null || { echo "no cargo in WSL"; exit 2; }',
    'rm -rf ~/drig-clippy/src && mkdir -p ~/drig-clippy/src ~/drig-clippy/target',
    "tar -C '$repoWsl' -cf - -T '$listWsl' | tar -C ~/drig-clippy/src -xf - || exit 2",
    'cd ~/drig-clippy/src',
    'export CARGO_TARGET_DIR=~/drig-clippy/target',
    "cargo clippy --release $scope --all-targets -- -D warnings"
)
$tmp = Join-Path ([System.IO.Path]::GetTempPath()) "drig-linux-clippy-$PID.sh"
[System.IO.File]::WriteAllText($tmp, ($lines -join "`n") + "`n", (New-Object System.Text.UTF8Encoding $false))
$tmpWsl = ConvertTo-WslPath $tmp
$start = Get-Date
try {
    if ($NoLock) {
        & wsl.exe -d $Distro --cd '~' -e bash $tmpWsl
    } else {
        & powershell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $PSScriptRoot 'build_lock.ps1') `
            -HoldMinutes $HoldMinutes wsl.exe -d $Distro --cd '~' -e bash $tmpWsl
    }
    $rc = $LASTEXITCODE
} finally {
    Remove-Item -Force $tmp, $list -ErrorAction SilentlyContinue
}
$secs = [int]((Get-Date) - $start).TotalSeconds
if ($rc -eq 0) { Write-Host "VERDICT pass: Linux Clippy $scope in $secs s; log $Log"; exit 0 }
if ($rc -eq 2) { Write-Host "VERDICT skip: WSL setup missing (see $Log)"; exit 2 }
if (Test-Path -LiteralPath $Log) {
    Get-Content -LiteralPath $Log | Select-String -Pattern '^(error|warning)(\[|:)|^\s+--> ' | Select-Object -First 20 | ForEach-Object { Write-Host "  $($_.Line)" }
}
Write-Host "VERDICT fail rc=${rc}: Linux Clippy $scope in $secs s; log $Log"
exit 1
