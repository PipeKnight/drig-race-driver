<#
.SYNOPSIS
Publish a prepared GitHub draft release and refresh the progress figures, pictures and README section.

.DESCRIPTION
The one command that ends a release (docs/TOOLCHAIN.md "Release"): the figures and pictures that the
README, docs/PROGRESS.md and the site show can only be measured on the owner's PC, so publishing and
measuring belong together. The coordinator prepares the draft first: tag pushed, notes written, files
and SHA256SUMS.txt uploaded.

    powershell -NoProfile -ExecutionPolicy Bypass -File tools\publish_release.ps1 -Tag v0.1.5 -DryRun   # check everything, change nothing
    powershell -NoProfile -ExecutionPolicy Bypass -File tools\publish_release.ps1 -Tag v0.1.5           # publish, then measure and push

Steps:
  1. Find the release -Tag on GitHub (gh). Refuse when it does not exist, when its tag is not on the
     remote, when it is not on origin/main's history, or when a file of the draft is missing: it needs
     SHA256SUMS.txt, and every other file but the licences must have a line in it.
  2. Publish the draft (gh release edit --draft=false --latest) and read it back. A release that is
     already public is left alone, so the command can be run again after a failed step 3.
  3. tools\progress_update.ps1 -Scenarios (-NoScenarios skips the suite: seconds instead of a build).
     It reads the list of releases again, measures, commits and pushes.
With -DryRun nothing is published or pushed: step 2 only says what it would do and step 3 runs with
-DryRun and without the scenario suite.
Ends with one verdict line: release=published|already-public|dry-run|failed and progress=ok|dry-run|failed.
Exit 0 only when both parts succeeded.
#>
param(
    [Parameter(Mandatory = $true)][ValidatePattern('^v\d+\.\d+\.\d+$')][string]$Tag,
    [switch]$DryRun,
    [switch]$NoScenarios
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version 3
$repo = Split-Path -Parent $PSScriptRoot
$release = 'failed'; $progress = 'not run'

function Invoke-Tool([string]$Exe, [string[]]$Arguments) {
    $saved = $ErrorActionPreference; $ErrorActionPreference = 'Continue'
    $out = @(& $Exe @Arguments 2>&1 | ForEach-Object { "$_" }); $code = $LASTEXITCODE
    $ErrorActionPreference = $saved
    if ($code -ne 0) { throw "$Exe $($Arguments[0..1] -join ' ') failed (exit $code): $(($out | Select-Object -Last 3) -join ' | ')" }
    return $out
}
function Get-Release {
    return ((Invoke-Tool 'gh' @('release', 'view', $Tag, '--json', 'tagName,name,isDraft,isPrerelease,url,assets')) -join "`n" | ConvertFrom-Json)
}

Push-Location -LiteralPath $repo
try {
    $r = Get-Release
    if ($r.isPrerelease) { throw "$Tag is marked as a pre-release" }
    $assets = @($r.assets | ForEach-Object { $_.name })
    Invoke-Tool 'git' @('fetch', '--quiet', 'origin', 'main') | Out-Null
    $refs = @(Invoke-Tool 'git' @('ls-remote', '--tags', 'origin', "refs/tags/$Tag", "refs/tags/$Tag^{}") | Where-Object { $_ -match "refs/tags/$([regex]::Escape($Tag))" })
    if (-not $refs.Count) { throw "the tag $Tag is not on origin: push it before the release is published" }
    $commit = (@($refs)[-1] -split '\s+')[0]  # the peeled commit of an annotated tag comes last
    & git merge-base --is-ancestor $commit origin/main 2>$null
    if ($LASTEXITCODE -ne 0) { throw "$Tag ($($commit.Substring(0, 12))) is not part of origin/main (or not fetched here)" }

    if (-not $r.isDraft) {
        $release = 'already-public'
        Write-Output "publish_release: $Tag is already public: $($r.url)"
    } else {
        if ($assets -notcontains 'SHA256SUMS.txt') { throw "the draft $Tag has no SHA256SUMS.txt" }
        $tmp = Join-Path ([IO.Path]::GetTempPath()) "drig-sums-$PID"
        New-Item -ItemType Directory -Force -Path $tmp | Out-Null
        try {
            Invoke-Tool 'gh' @('release', 'download', $Tag, '--pattern', 'SHA256SUMS.txt', '--dir', $tmp, '--clobber') | Out-Null
            $sums = Get-Content -Raw -LiteralPath (Join-Path $tmp 'SHA256SUMS.txt')
        } finally { Remove-Item -LiteralPath $tmp -Recurse -Force -ErrorAction SilentlyContinue }
        $unlisted = @($assets | Where-Object { $_ -ne 'SHA256SUMS.txt' -and $_ -notlike '*LICENSES*' -and $sums -notmatch [regex]::Escape($_) })
        if ($unlisted.Count) { throw "SHA256SUMS.txt has no line for: $($unlisted -join ', ')" }
        $listed = @([regex]::Matches($sums, '(?m)^[0-9a-fA-F]{64}\s+\*?(\S+)\s*$') | ForEach-Object { $_.Groups[1].Value })
        $absent = @($listed | Where-Object { $assets -notcontains $_ })
        if ($absent.Count) { throw "listed in SHA256SUMS.txt but not uploaded: $($absent -join ', ')" }
        Write-Output "publish_release: draft '$($r.name)', $($assets.Count) files, tag at $($commit.Substring(0, 12))"
        if ($DryRun) {
            $release = 'dry-run'
            Write-Output "publish_release: would run: gh release edit $Tag --draft=false --latest"
        } else {
            Invoke-Tool 'gh' @('release', 'edit', $Tag, '--draft=false', '--latest') | Out-Null
            $r = Get-Release
            if ($r.isDraft) { throw "$Tag is still a draft after gh release edit" }
            $release = 'published'
            Write-Output "publish_release: published $($r.url)"
        }
    }

    $progress = 'failed'
    $more = @(if ($DryRun) { '-DryRun' } elseif (-not $NoScenarios) { '-Scenarios' })
    & powershell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $PSScriptRoot 'progress_update.ps1') @more | ForEach-Object { Write-Output "  $_" }
    if ($LASTEXITCODE -eq 0) { $progress = if ($DryRun) { 'dry-run' } else { 'ok' } }
    else { Write-Output "publish_release: the figures were not refreshed; run this command again with the same -Tag" }
} catch {
    Write-Output "publish_release: $_"
} finally { Pop-Location }
Write-Output "release=$release; progress=$progress"
if ($release -eq 'failed' -or $progress -notin @('ok', 'dry-run')) { exit 1 }
exit 0
