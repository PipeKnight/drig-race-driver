<#
.SYNOPSIS
Shared functions of prune_build_dirs.ps1 and cap_build_dirs.ps1: map checkouts to their cargo build dirs, measure a build dir and delete one safely.

.DESCRIPTION
Dot-source it:  . (Join-Path $PSScriptRoot 'build_dir_lib.ps1')

- Get-BuildDir DIR: the build dir that `cargo metadata --no-deps --offline` reports for the
  checkout DIR (C:/cargo-build/{2 hex}/{14 hex}, ~/.cargo/config.toml, F328), or $null.
- Get-LiveBuildDirs REPO: a hashtable lower-case build dir -> checkout for every checkout of
  `git -C REPO worktree list` (the main checkout, child worktrees, Codex's worktrees, nested
  ones such as Codex's local/source-staging checkouts).
- Measure-Dir DIR [-SkipLinks]: bytes, file count and newest file time (local time) of a tree.
  Without -SkipLinks it throws on any junction, symlink or other reparse point in it, which is
  what a delete needs; with -SkipLinks it skips them (counting them in Links) for sizes only.
  Compiled C# (about 1 s once per process), several times faster than a PowerShell loop.
- Remove-BuildTree ROOT DIR: deletes DIR with `rd /s /q` after Test-BuildTreeTarget accepted it.
- Test-BuildTreeTarget ROOT DIR: $null when DIR may be deleted, else the reason. Allowed are
  ROOT\{2 hex}\{14 hex} (a whole build dir) and its profile dirs ROOT\{2 hex}\{14 hex}\debug and
  ROOT\{2 hex}\{14 hex}\{target triple}\debug; ROOT and every directory on the way must be real
  directories, not reparse points.

Safety (Codex G448/G451, F1118; DISK_USAGE section 9): the caller measures the tree with
Measure-Dir (no -SkipLinks) right before the delete, so rd never meets a link inside it.
#>

if (-not (Get-Command cargo -ErrorAction SilentlyContinue) -and (Test-Path "$env:USERPROFILE\.cargo\bin\cargo.exe")) {
    $env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
}

function Get-BuildDir([string]$Dir) {
    if (-not (Test-Path -LiteralPath (Join-Path $Dir 'Cargo.toml'))) { return $null }
    Push-Location -LiteralPath $Dir
    $saved = $ErrorActionPreference; $ErrorActionPreference = 'Continue'
    try {
        $json = cargo metadata --format-version 1 --no-deps --offline 2>$null
        if ($LASTEXITCODE -ne 0) { return $null }
        $b = ($json | Out-String | ConvertFrom-Json).build_directory
        if (-not $b) { return $null }
        return ($b -replace '/', '\').TrimEnd('\')
    } catch { return $null } finally { $ErrorActionPreference = $saved; Pop-Location }
}

function Get-LiveBuildDirs([string]$Repo) {
    $live = @{}
    foreach ($line in @(git -C $Repo worktree list --porcelain)) {
        if ($line -notlike 'worktree *') { continue }
        $wt = $line.Substring(9) -replace '/', '\'
        if (-not (Test-Path -LiteralPath $wt)) { continue }
        $b = Get-BuildDir $wt
        if ($b) { $live[$b.ToLower()] = $wt }
    }
    return $live
}

if (-not ('GridBuildDirMeasure' -as [type])) {
    Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.IO;
public static class GridBuildDirMeasure {
    // Returns { bytes, files, newest (UTC), links }. Throws on a reparse point unless skipLinks.
    public static object[] Measure(string dir, bool skipLinks) {
        long bytes = 0, files = 0; int links = 0;
        DateTime newest = DateTime.MinValue;
        var stack = new Stack<DirectoryInfo>();
        stack.Push(new DirectoryInfo(dir));
        while (stack.Count > 0) {
            DirectoryInfo d = stack.Pop();
            if ((d.Attributes & FileAttributes.ReparsePoint) != 0) {
                if (skipLinks) { links++; continue; }
                throw new InvalidOperationException("refusing to traverse linked build directory: " + d.FullName);
            }
            foreach (FileSystemInfo e in d.EnumerateFileSystemInfos()) {
                DirectoryInfo sub = e as DirectoryInfo;
                if (sub != null) { stack.Push(sub); continue; }
                if ((e.Attributes & FileAttributes.ReparsePoint) != 0) {
                    if (skipLinks) { links++; continue; }
                    throw new InvalidOperationException("refusing linked file in build directory: " + e.FullName);
                }
                FileInfo f = (FileInfo)e;
                bytes += f.Length; files++;
                if (f.LastWriteTimeUtc > newest) newest = f.LastWriteTimeUtc;
            }
        }
        return new object[] { bytes, files, newest, links };
    }
}
'@
}

function Measure-Dir([string]$Dir, [switch]$SkipLinks) {
    try { $r = [GridBuildDirMeasure]::Measure($Dir, [bool]$SkipLinks) }
    catch { $e = $_.Exception; if ($e.InnerException) { $e = $e.InnerException }; throw $e.Message }
    $newest = if ($r[2] -eq [datetime]::MinValue) { [datetime]::MinValue } else { ([datetime]$r[2]).ToLocalTime() }
    [pscustomobject]@{ Bytes = [long]$r[0]; Files = [long]$r[1]; Newest = $newest; Links = [int]$r[3] }
}

function Test-BuildTreeTarget([string]$Root, [string]$Dir) {
    $rootItem = Get-Item -LiteralPath $Root -Force -ErrorAction SilentlyContinue
    if (-not $rootItem -or -not $rootItem.PSIsContainer) { return "build root $Root is not a directory" }
    if ($rootItem.Attributes.HasFlag([IO.FileAttributes]::ReparsePoint)) { return "build root $Root is a link" }
    $item = Get-Item -LiteralPath $Dir -Force -ErrorAction SilentlyContinue
    if (-not $item -or -not $item.PSIsContainer) { return "$Dir is not a directory" }
    $chain = @()
    for ($cur = $item; $cur -and $cur.FullName.TrimEnd('\') -ne $rootItem.FullName.TrimEnd('\'); $cur = $cur.Parent) { $chain = @($cur) + $chain }
    if (-not $cur) { return "$Dir is outside the build root $Root" }
    foreach ($c in $chain) { if ($c.Attributes.HasFlag([IO.FileAttributes]::ReparsePoint)) { return "$($c.FullName) is a link" } }
    $names = @($chain | ForEach-Object { $_.Name })
    if ($names.Count -lt 2 -or $names[0] -notmatch '^[0-9a-f]{2}$' -or $names[1] -notmatch '^[0-9a-f]{14}$') {
        return "$Dir is not a {2 hex}\{14 hex} build dir under $Root"
    }
    if ($names.Count -eq 2) { return $null }
    if ($names.Count -eq 3 -and $names[2] -eq 'debug') { return $null }
    if ($names.Count -eq 4 -and $names[2] -match '^[a-z0-9_]+(-[a-z0-9_.]+){2,4}$' -and $names[3] -eq 'debug') { return $null }
    return "$Dir is neither a build dir nor one of its debug profile dirs"
}

function Remove-BuildTree([string]$Root, [string]$Dir) {
    $why = Test-BuildTreeTarget $Root $Dir
    if ($why) { throw "refusing to delete: $why" }
    # rd is much faster than Remove-Item on tens of thousands of files; the caller's Measure-Dir
    # refused any reparse point inside the tree, so rd cannot leave it.
    $full = (Get-Item -LiteralPath $Dir -Force).FullName
    cmd /c "rd /s /q `"$full`"" 2>$null
    if (Test-Path -LiteralPath $full) { throw "could not delete $full completely (a process may hold a file)" }
}
