<#
.SYNOPSIS
Sample the memory of the build lock's holders: private commit of each holder's process tree and the system commit, for the slot memory guard (docs/TOOLCHAIN.md "Build lock").

.DESCRIPTION
Read-only: reads the holder records (lock, lock.2, lock.3) of the build lock root the same way
waiters do and never opens one for writing. Every -IntervalSeconds it sums PrivatePageCount
(private commit) and WorkingSetSize over each holder's live descendants (cargo, rustc, the
linker, test binaries) and records the system's Committed Bytes, Commit Limit and Available
MBytes. At -Minutes it prints one line per hold seen: its purpose, how long it was sampled, the
peak tree commit, the peak working set and when the peak came, plus the system commit range.

    powershell -NoProfile -File tools\build_lock_memsample.ps1 -Minutes 60
    powershell -NoProfile -File tools\build_lock_memsample.ps1 -Minutes 30 -IntervalSeconds 1 -Out local\build-mem\run2

Samples go to <Out>\samples.csv, the summary to <Out>\summary.txt (default local\build-mem\<time>).
#>
param(
    [double]$Minutes = 60,
    [double]$IntervalSeconds = 2,
    [string]$Out = ''
)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'build_lock.ps1')
if (-not $Out) { $Out = Join-Path (Split-Path $PSScriptRoot -Parent) ("local\build-mem\" + (Get-Date -Format 'yyyyMMdd-HHmmss')) }
New-Item -ItemType Directory -Force -Path $Out | Out-Null
$csv = Join-Path $Out 'samples.csv'
[IO.File]::WriteAllText($csv, "utc,holder_pid,slot,purpose,tree_procs,tree_private_mib,tree_ws_mib,sys_commit_gib,commit_limit_gib,avail_gib`r`n")
$holds = @{}
$sysMin = [double]::MaxValue; $sysMax = 0.0
$end = (Get-Date).AddMinutes($Minutes)
while ((Get-Date) -lt $end) {
    $t = [DateTime]::UtcNow
    $mem = Get-BuildLockCommit
    $table = @(Get-CimInstance Win32_Process -Property ProcessId, ParentProcessId, Name, CreationDate, PrivatePageCount, WorkingSetSize -ErrorAction SilentlyContinue)
    $byId = @{}; foreach ($p in $table) { $byId[[int]$p.ProcessId] = $p }
    $sysGiB = $mem.CommittedBytes / 1GB
    if ($sysGiB -lt $sysMin) { $sysMin = $sysGiB }; if ($sysGiB -gt $sysMax) { $sysMax = $sysGiB }
    foreach ($h in @(Get-BuildLockHolders 'build')) {
        $r = $h.Record
        $ids = @([int]$r.pid) + @(Get-BuildLockDescendants @([int]$r.pid) $table)
        $priv = 0.0; $ws = 0.0; $n = 0
        foreach ($id in $ids) { if ($byId.ContainsKey($id)) { $priv += [double]$byId[$id].PrivatePageCount; $ws += [double]$byId[$id].WorkingSetSize; $n++ } }
        $key = "$($r.pid)-$($r.started_utc)"
        if (-not $holds.ContainsKey($key)) { $holds[$key] = [pscustomobject]@{ Pid = $r.pid; Purpose = "$($r.purpose)"; Worktree = "$($r.worktree)"; Slot = $h.Slot; First = $t; Last = $t; PeakPriv = 0.0; PeakWs = 0.0; PeakAt = $t; Started = $r.started_utc } }
        $o = $holds[$key]; $o.Last = $t
        if ($priv -gt $o.PeakPriv) { $o.PeakPriv = $priv; $o.PeakAt = $t }
        if ($ws -gt $o.PeakWs) { $o.PeakWs = $ws }
        $purpose = ("$($r.purpose)" -replace '[,"\r\n]', ' ')
        if ($purpose.Length -gt 80) { $purpose = $purpose.Substring(0, 80) }
        [IO.File]::AppendAllText($csv, ("{0},{1},{2},{3},{4},{5:F0},{6:F0},{7:F2},{8:F2},{9:F2}`r`n" -f $t.ToString('o'), $r.pid, $h.Slot, $purpose, $n, ($priv / 1MB), ($ws / 1MB), $sysGiB, ($mem.CommitLimit / 1GB), ($mem.AvailableBytes / 1GB)))
    }
    Start-Sleep -Milliseconds ([int]($IntervalSeconds * 1000))
}
$lines = New-Object System.Collections.Generic.List[string]
foreach ($o in @($holds.Values | Sort-Object First)) {
    $started = try { [DateTime]::Parse($o.Started).ToUniversalTime() } catch { $o.First }
    $lines.Add(("pid {0} slot {1} [{2}] in {3}: sampled {4:N1} min (hold age at first sample {5:N1} min); peak tree private {6:N2} GiB at {7:N1} min into the hold, peak working set {8:N2} GiB" -f
        $o.Pid, $o.Slot, $o.Purpose, $o.Worktree, ($o.Last - $o.First).TotalMinutes, ($o.First - $started).TotalMinutes, ($o.PeakPriv / 1GB), ($o.PeakAt - $started).TotalMinutes, ($o.PeakWs / 1GB)))
}
$lines.Add(("system committed {0:N1}..{1:N1} GiB of {2:N1} GiB limit during the run; samples {3}" -f $sysMin, $sysMax, ((Get-BuildLockCommit).CommitLimit / 1GB), $csv))
[IO.File]::WriteAllLines((Join-Path $Out 'summary.txt'), $lines)
$lines | ForEach-Object { Write-Output "build_lock_memsample: $_" }
