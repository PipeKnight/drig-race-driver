<#
.SYNOPSIS
Measure DRIG progress on a fresh origin/main and push the new figures, badges and pictures.

.DESCRIPTION
The figures in docs/progress (and the history chart docs/progress/history.svg) can only be measured on
the owner's PC: the code numbers need the private Ghidra function list in the main checkout's
local/re-cache (docs/PROGRESS.md section 7). CI only checks them. This script is the one command that
refreshes them. tools\publish_release.ps1 runs it right after it publishes a release (docs/TOOLCHAIN.md
"Release"); push_main warns while a published release has not been measured.

    powershell -NoProfile -ExecutionPolicy Bypass -File tools\progress_update.ps1             # measure, commit, push
    powershell -NoProfile -ExecutionPolicy Bypass -File tools\progress_update.ps1 -Scenarios  # also rerun the scenario suite
    powershell -NoProfile -ExecutionPolicy Bypass -File tools\progress_update.ps1 -DryRun     # measure and commit, no push

Steps:
  1. git fetch; a temporary detached worktree of origin/main in the main checkout's
     local\progress\wt-<time>.
  2. With -Scenarios: tools\seed_build_dir.ps1, then tools\scenario_progress.py with the game data
     through the build lock (-ScenarioMinutes, default 40), writing local\progress\scenarios-local.json.
     Without it the previous local scenario result stays in progress.json.
  3. tools\progress_report.py --releases (with --scenarios when step 2 ran), then --check. It rewrites
     docs/progress, the figures in docs/PROGRESS.md and, where it has the markers, the README's
     Progress section.
  4. No change in those files: nothing to commit. Otherwise one commit as the owner and
     tools\push_main.ps1 (docs tier: seconds), unless -DryRun.
  5. After -Scenarios tools\prune_build_dirs.ps1 -ForWorktree; git worktree remove, also after a failure.
Before the verdict it lists the items of docs/progress/features.tsv whose backlog rows closed since the
last measurement: look at each and edit its line when the state has changed.
Ends with one verdict line: progress=pushed|unchanged|dry-run|failed, the summary line of the
report and the path of the full log. Exit 0 unless a step failed.
#>
param(
    [switch]$Scenarios,
    [switch]$DryRun,
    [int]$ScenarioMinutes = 40,
    [string]$GameRoot = 'C:\Program Files (x86)\Steam\steamapps\common\Grid',
    [string]$Remote = 'origin',
    [string]$Branch = 'main',
    [string]$CommitName = 'Evgeniy Lupashin',
    [string]$CommitEmail = '34810566+PipeKnight@users.noreply.github.com'
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version 3

$here = Split-Path -Parent $PSScriptRoot
$common = (& git -C $here rev-parse --path-format=absolute --git-common-dir).Trim()
$main = Split-Path -Parent $common
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$work = Join-Path $main 'local\progress'
New-Item -ItemType Directory -Force -Path $work | Out-Null
$wt = Join-Path $work "wt-$stamp"
$log = Join-Path $work "update-$stamp.log"
$cargoBin = Join-Path $env:USERPROFILE '.cargo\bin'
if (-not (Get-Command cargo -ErrorAction SilentlyContinue) -and (Test-Path -LiteralPath $cargoBin)) { $env:PATH = "$cargoBin;$env:PATH" }
$python = (Get-Command py -ErrorAction SilentlyContinue)
$py = if ($python) { @('py', '-I') } else { @('python', '-I') }

function Write-Log([string]$s) { Add-Content -LiteralPath $log -Value $s -Encoding UTF8 }
function Invoke-Logged([string]$What, [string]$Exe, [string[]]$Arguments) {
    Write-Log "== $What`: $Exe $($Arguments -join ' ')"
    $saved = $ErrorActionPreference; $ErrorActionPreference = 'Continue'
    $out = & $Exe @Arguments 2>&1
    $code = $LASTEXITCODE
    $ErrorActionPreference = $saved
    foreach ($l in @($out)) { Write-Log ([string]$l) }
    if ($code -ne 0) { throw "$What failed (exit $code); last lines: $((@($out) | Select-Object -Last 3) -join ' | ')" }
    return @($out)
}

$verdict = 'failed'; $summary = ''; $made = $false; $todo = @()
$files = @('docs/progress', 'docs/PROGRESS.md', 'README.md')
try {
    Invoke-Logged 'fetch' 'git' @('-C', $main, 'fetch', '--quiet', $Remote, $Branch) | Out-Null
    Invoke-Logged 'worktree' 'git' @('-C', $main, 'worktree', 'add', '--quiet', '--detach', $wt, "$Remote/$Branch") | Out-Null
    $made = $true
    $rev = (& git -C $wt rev-parse --short=12 HEAD).Trim()
    Push-Location -LiteralPath $wt
    try {
        $last = [string](Get-Content -Raw -Encoding UTF8 -LiteralPath 'docs\progress\progress.json' | ConvertFrom-Json).date
        $todo = @(Invoke-Logged 'features review' $py[0] @($py[1], 'tools\progress_features.py', '--review', '--since', $last))
        $reportArgs = @('tools\progress_report.py', '--releases')
        if ($Scenarios) {
            $json = Join-Path $work 'scenarios-local.json'
            Invoke-Logged 'seed build dir' 'powershell' @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', 'tools\seed_build_dir.ps1') | Out-Null
            Invoke-Logged 'scenarios' 'powershell' @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', 'tools\build_lock.ps1',
                '-HoldMinutes', "$ScenarioMinutes", $py[0], $py[1], 'tools\scenario_progress.py', '--game-root', $GameRoot, '--json', $json) | Out-Null
            $reportArgs += @('--scenarios', $json)
        }
        $out = Invoke-Logged 'report' $py[0] (@($py[1]) + $reportArgs)
        $summary = [string](@($out) | Where-Object { "$_" -like 'progress:*' } | Select-Object -Last 1)
        Invoke-Logged 'check' $py[0] @($py[1], 'tools\progress_report.py', '--check') | Out-Null
        $changed = @(& git status --porcelain -- @files)
        if ($changed.Count -eq 0) {
            $verdict = 'unchanged'
        } else {
            Invoke-Logged 'add' 'git' (@('add', '--') + $files) | Out-Null
            $date = Get-Date -Format 'yyyy-MM-dd'
            Invoke-Logged 'commit' 'git' @('-c', "user.name=$CommitName", '-c', "user.email=$CommitEmail", 'commit', '--quiet',
                '-m', "Progress figures for $date at $rev", '-m', 'Measured by tools/progress_update.ps1 (docs/PROGRESS.md section 7).') | Out-Null
            if ($DryRun) {
                $verdict = 'dry-run'
            } else {
                Invoke-Logged 'push' 'powershell' @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', 'tools\push_main.ps1') | Out-Null
                $verdict = 'pushed'
            }
        }
    } finally { Pop-Location }
} catch {
    Write-Log "ERROR: $_"
    $summary = "$_"
} finally {
    if ($made) {
        $saved = $ErrorActionPreference; $ErrorActionPreference = 'Continue'
        # Only the scenario run builds with cargo; without it the worktree has no build dir to prune.
        if ($Scenarios) { & powershell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $wt 'tools\prune_build_dirs.ps1') -ForWorktree $wt -Apply 2>&1 | ForEach-Object { Write-Log "prune: $_" } }
        & git -C $main worktree remove --force $wt 2>&1 | ForEach-Object { Write-Log "remove: $_" }
        $ErrorActionPreference = $saved
    }
}
foreach ($t in $todo) { Write-Output "$t" }
Write-Output "progress=$verdict; $summary; log $log"
if ($verdict -eq 'failed') { exit 1 }
exit 0
