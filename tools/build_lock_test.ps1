<#
.SYNOPSIS
Self-test of the build lock's hold limit (tools\build_lock.ps1) against a private lock root; prints one verdict line.

.DESCRIPTION
Sets GRID_BUILD_LOCK_ROOT to a new folder (-Root, default a new folder in %TEMP%), so the real
lock in C:\cargo-build\build-lock and its holders are never touched, and runs ten cases with
dummy PowerShell processes that carry a unique tag in their command line (the survivor check and
the final cleanup look only at those):

  wrapper-timeout  build_lock.ps1 -HoldMinutes 0.2 with a child that starts a grandchild through
                   an intermediate process that exits at once (an orphan, like a cargo test
                   binary) and then sleeps: exit 124, a "wrapper:" line in timeouts.log, no
                   survivor (child, orphan, watchdog), lock free.
  normal           a command that finishes in time: its exit code (3) and output pass through,
                   holds.log gains a line, no timeout line, lock free.
  nested           a holder that runs the wrapper as its child: the child runs under the
                   parent's hold at once ("held by parent") and exits 0.
  watchdog         a holder that ignores its limit (-HoldMinutes 0.05, -GraceSeconds 15) with an
                   orphaned grandchild: -Status prints OVER LIMIT; the watchdog then kills the
                   holder and the orphan, writes a "watchdog:" line, and the lock is free.
  step-timeout     the prepush step runner's functions (Invoke-BuildLockCmdLine with a deadline,
                   Get-BuildLockHangReport) on a fake test binary that prints libtest's "has
                   been running for over 60 seconds" line and hangs: exit 124, the report quotes
                   that line, no survivor.
  gpu              while a holder keeps the build lock, the wrapper with -Gpu runs at once (the
                   gpu lock is separate), reports how long the build lock was held by others
                   and writes a 7-column line to gpu\holds.log; -Status lists all three locks.
  priority         while a holder keeps the build lock, an ordinary waiter queues, then a
                   -Priority waiter: the priority waiter runs first.
  lock-order       a holder of the gpu lock that asks for the build lock is refused.
  queue-robust     the queue under PowerShell 7 and concurrent deletes (in a child process on
                   this root): a record whose pid_start is a DateTime (pwsh's ConvertFrom-Json)
                   looks dead until ConvertTo-BuildLockRecord turns it back into its string;
                   Get-BuildLockQueue keeps the caller's own entry and an unreadable old entry
                   whose file-name pid is alive, and removes one whose pid is gone; while another
                   process holds an entry open while its delete is pending, a plain WriteAllText of it
                   fails and Write-BuildLockEntry succeeds once the handle closes.
  history          history.jsonl: the normal case wrote queued, acquired and released (exit 3,
                   outcome failed) under one hold id; the wrapper timeout released with outcome
                   killed-at-limit (exit 124); the watchdog wrote a killed-at-limit event; and
                   tools\lock_board.py --json on this root shows those outcomes and three free
                   locks.

About 2 min. Exit code 0 when every case passed.

    powershell -NoProfile -ExecutionPolicy Bypass -File tools\build_lock_test.ps1 [-Root DIR]
#>
param([string]$Root)
$ErrorActionPreference = 'Stop'
if (-not $Root) { $Root = Join-Path ([IO.Path]::GetTempPath()) ('build-lock-test-{0}-{1}' -f (Get-Date -Format 'yyyyMMdd-HHmmss'), $PID) }
$Root = [IO.Path]::GetFullPath($Root)
New-Item -ItemType Directory -Force -Path $Root | Out-Null
$env:GRID_BUILD_LOCK_ROOT = $Root
foreach ($v in 'GRID_BUILD_LOCK', 'GRID_GPU_LOCK', 'GRID_PUSH_LOCK', 'GRID_GPU_LOCK_ROOT', 'GRID_PUSH_LOCK_ROOT') { Remove-Item "Env:\$v" -ErrorAction SilentlyContinue }
$lockScript = Join-Path $PSScriptRoot 'build_lock.ps1'
$ps = Join-Path $PSHOME 'powershell.exe'
$tag = "bltest$PID$((Get-Date).Ticks % 100000)"
$work = Join-Path $Root 'scripts'
New-Item -ItemType Directory -Force -Path $work | Out-Null
# No Cargo.toml here: the "started from this checkout's target dir" rule matches nothing.
Set-Location -LiteralPath $Root

# ---- dummy processes ----------------------------------------------------------------------------
Set-Content -LiteralPath (Join-Path $work 'sleeper.ps1') -Encoding ascii -Value 'param([string]$Tag) Start-Sleep -Seconds 600'
# Starts the sleeper and exits at once: the sleeper's parent is gone (an orphan).
Set-Content -LiteralPath (Join-Path $work 'spawn.ps1') -Encoding ascii -Value @'
param([string]$Tag)
Start-Process -FilePath "$PSHOME\powershell.exe" -WindowStyle Hidden -ArgumentList @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "`"$PSScriptRoot\sleeper.ps1`"", $Tag)
'@
Set-Content -LiteralPath (Join-Path $work 'child.ps1') -Encoding ascii -Value @'
param([string]$Tag, [int]$Sleep = 600)
& "$PSHOME\powershell.exe" -NoProfile -ExecutionPolicy Bypass -File "$PSScriptRoot\spawn.ps1" $Tag
[Console]::Out.WriteLine("child $Tag started its orphan"); [Console]::Out.Flush()
Start-Sleep -Seconds $Sleep
exit 3
'@
Set-Content -LiteralPath (Join-Path $work 'faketest.ps1') -Encoding ascii -Value @'
param([string]$Tag)
& "$PSHOME\powershell.exe" -NoProfile -ExecutionPolicy Bypass -File "$PSScriptRoot\spawn.ps1" $Tag
foreach ($l in @('running 2 tests', 'test quick::one ... ok', 'test hung::forever has been running for over 60 seconds')) { [Console]::Out.WriteLine($l) }
[Console]::Out.Flush()
Start-Sleep -Seconds 600
'@
# A holder of the lock. Mode nested: runs the wrapper as its child. Mode ignore: starts an orphan
# and sleeps past its limit.
Set-Content -LiteralPath (Join-Path $work 'holder.ps1') -Encoding ascii -Value @'
param([string]$LockScript, [string]$Mode, [string]$Tag, [string]$Result)
. $LockScript
if ($Mode -eq 'nested') {
    $lock = Enter-BuildLock -Purpose "test nested $Tag" -HoldMinutes 2
    $t0 = Get-Date
    $ErrorActionPreference = 'Continue'
    $out = & "$PSHOME\powershell.exe" -NoProfile -ExecutionPolicy Bypass -File $LockScript "$PSHOME\powershell.exe" -NoProfile -Command "exit 0" 2>&1 | Out-String
    $code = $LASTEXITCODE
    Exit-BuildLock $lock
    [IO.File]::WriteAllText($Result, (@{ code = $code; out = $out; seconds = ((Get-Date) - $t0).TotalSeconds } | ConvertTo-Json -Compress))
} elseif ($Mode -eq 'hold') {
    # Holds the build lock for 12 s; $Result is the marker written once it holds.
    $lock = Enter-BuildLock -Purpose "test hold $Tag" -HoldMinutes 1
    [IO.File]::WriteAllText($Result, 'held')
    Start-Sleep -Seconds 12
    Exit-BuildLock $lock
} elseif ($Mode -eq 'order') {
    $lock = Enter-BuildLock -Kind gpu -Purpose "test order $Tag" -HoldMinutes 1
    $msg = 'not refused'
    try { $b = Enter-BuildLock -Purpose "test order inner $Tag" -HoldMinutes 1 -TimeoutMinutes 0.2; Exit-BuildLock $b } catch { $msg = "$_" }
    Exit-BuildLock $lock
    [IO.File]::WriteAllText($Result, $msg)
} else {
    $lock = Enter-BuildLock -Purpose "test ignore-limit $Tag" -HoldMinutes 0.05 -GraceSeconds 15
    & "$PSHOME\powershell.exe" -NoProfile -ExecutionPolicy Bypass -File "$PSScriptRoot\spawn.ps1" $Tag
    Start-Sleep -Seconds 600
}
'@
# Queue robustness (case queue-robust). Prints problems, one per line, to $Result.
Set-Content -LiteralPath (Join-Path $work 'queuecheck.ps1') -Encoding ascii -Value @'
param([string]$LockScript, [string]$Tag, [string]$Result, [int]$LivePid)
. $LockScript
$p = @()
$start = (Get-Process -Id $PID).StartTime.ToUniversalTime()
$pwshShaped = [pscustomobject]@{ pid = $PID; pid_start = $start }
if (-not (Test-BuildLockRecordDead $pwshShaped)) { $p += 'control: a DateTime pid_start did not look dead (the pwsh fault no longer reproduces)' }
if (Test-BuildLockRecordDead (ConvertTo-BuildLockRecord $pwshShaped)) { $p += 'normalised pwsh record still looks dead' }
$q = Join-Path (Get-BuildLockRoot 'build') 'queue'
New-Item -ItemType Directory -Force -Path $q | Out-Null
$dead = 999999; while (Get-Process -Id $dead -ErrorAction SilentlyContinue) { $dead++ }
$t = [DateTime]::UtcNow.Ticks
$own = Join-Path $q ('{0:D19}-{1}.json' -f $t, $PID)
$liveFile = Join-Path $q ('{0:D19}-{1}.json' -f ($t + 1), $LivePid)
$deadFile = Join-Path $q ('{0:D19}-{1}.json' -f ($t + 2), $dead)
[IO.File]::WriteAllText($own, (@{ pid = $PID; pid_start = 'not the start time'; purpose = "own $Tag" } | ConvertTo-Json -Compress))
[IO.File]::WriteAllText($liveFile, '')
[IO.File]::WriteAllText($deadFile, '')
foreach ($f in $liveFile, $deadFile) { (Get-Item -LiteralPath $f).LastWriteTime = (Get-Date).AddMinutes(-1) }
$live = @(Get-BuildLockQueue 'build')
if (-not (Test-Path -LiteralPath $own)) { $p += 'own entry was deleted' }
elseif (-not ($live | Where-Object { $_.File -eq $own })) { $p += 'own entry not listed as live' }
if (-not (Test-Path -LiteralPath $liveFile)) { $p += 'unreadable entry of a live pid was deleted' }
if (Test-Path -LiteralPath $deadFile) { $p += 'unreadable old entry of a dead pid was kept' }
Remove-Item -LiteralPath $own, $liveFile -Force -ErrorAction SilentlyContinue
$entry = Join-Path $q ('{0:D19}-{1}.json' -f ($t + 3), $PID)
[IO.File]::WriteAllText($entry, '{}')
$marker = "$entry.held"
$holder = Start-Process -FilePath $script:BuildLockPowerShell -WindowStyle Hidden -PassThru -ArgumentList @('-NoProfile', '-Command',
    "`$h = [IO.File]::Open('$entry', 'Open', 'Read', 'ReadWrite,Delete'); [IO.File]::WriteAllText('$marker', 'x'); Start-Sleep -Milliseconds 1500; `$h.Close() # $Tag")
for ($i = 0; $i -lt 100 -and -not (Test-Path -LiteralPath $marker); $i++) { Start-Sleep -Milliseconds 100 }
# A delete that is still pending while another handle is open: CreateFile of the name fails
# with access denied (what a requeue hit while a pwsh waiter deleted entries in a loop). A plain
# delete here uses POSIX semantics and frees the name at once, so the test marks the file with
# the legacy disposition, which keeps it pending until the holder closes its handle.
Add-Type -TypeDefinition 'using System; using System.Runtime.InteropServices; using Microsoft.Win32.SafeHandles; public static class BuildLockTestDisposition { [DllImport("kernel32.dll", SetLastError = true)] static extern bool SetFileInformationByHandle(SafeFileHandle h, int cls, ref int info, int size); public static bool MarkDelete(SafeFileHandle h) { int one = 1; return SetFileInformationByHandle(h, 4, ref one, 4); } }'
$d = New-Object IO.FileStream($entry, 'Open', ([Security.AccessControl.FileSystemRights]'Delete,Read'), 'ReadWrite,Delete', 4096, 'None')
if (-not [BuildLockTestDisposition]::MarkDelete($d.SafeFileHandle)) { $p += 'could not mark the entry for deletion' }
$d.Dispose()
$plain = 'succeeded'
try { [IO.File]::WriteAllText($entry, '{}') } catch { $e = $_.Exception; if ($e.InnerException) { $e = $e.InnerException }; $plain = $e.GetType().Name }
if ($plain -eq 'succeeded') { $p += 'control: plain write during a pending delete succeeded (the race no longer reproduces)' }
try { Write-BuildLockEntry $entry '{"ok":1}' } catch { $p += "Write-BuildLockEntry failed: $($_.Exception.Message)" }
if ((Get-Content -Raw -LiteralPath $entry -ErrorAction SilentlyContinue) -notmatch 'ok') { $p += 'entry not written' }
$null = $holder.WaitForExit(10000)
Remove-Item -LiteralPath $entry, $marker -Force -ErrorAction SilentlyContinue
[IO.File]::WriteAllText($Result, (@($p) + "plain write: $plain") -join "`n")
'@
# The prepush step runner on a hung fake test.
Set-Content -LiteralPath (Join-Path $work 'harness.ps1') -Encoding ascii -Value @'
param([string]$LockScript, [string]$Tag, [string]$Result)
. $LockScript
$lock = Enter-BuildLock -Purpose "test step-timeout $Tag" -HoldMinutes 2
$log = Join-Path (Split-Path $Result) 'step.log'
$r = Invoke-BuildLockCmdLine "`"$PSHOME\powershell.exe`" -NoProfile -ExecutionPolicy Bypass -File `"$PSScriptRoot\faketest.ps1`" $Tag > `"$log`" 2>&1" (Get-Date).AddSeconds(10)
$report = @(Get-BuildLockHangReport $log)
Exit-BuildLock $lock
[IO.File]::WriteAllText($Result, (@{ code = $r.ExitCode; timed_out = $r.TimedOut; killed = @($r.Killed); report = $report; seconds = $r.Seconds } | ConvertTo-Json -Compress))
'@

function Get-Tagged {
    @(Get-CimInstance Win32_Process -Property ProcessId, CommandLine | Where-Object { $_.ProcessId -ne $PID -and "$($_.CommandLine)" -like "*$tag*" })
}
# Watchdogs of this test's lock root (their spec is base64 JSON).
function Get-TestWatchdogs {
    @(Get-CimInstance Win32_Process -Filter "Name='powershell.exe'" -Property ProcessId, CommandLine | Where-Object {
        $m = [regex]::Match("$($_.CommandLine)", '-Watchdog\s+(\S+)')
        if (-not $m.Success) { return $false }
        try { ([Text.Encoding]::UTF8.GetString([Convert]::FromBase64String($m.Groups[1].Value)) | ConvertFrom-Json).root.StartsWith($Root, [StringComparison]::OrdinalIgnoreCase) } catch { $false }
    })
}
function Get-Survivors {
    Start-Sleep -Seconds 2
    $s = @(Get-Tagged) + @(Get-TestWatchdogs)
    return @($s | ForEach-Object { "pid $($_.ProcessId)" })
}
function Test-Free { return ((& $ps -NoProfile -ExecutionPolicy Bypass -File $lockScript -Status | Out-String) -match 'build_lock: free') }
function Get-History {
    $f = Join-Path $Root 'history.jsonl'
    if (-not (Test-Path -LiteralPath $f)) { return @() }
    return @(Get-Content -LiteralPath $f | Where-Object { $_.Trim() } | ForEach-Object { try { $_ | ConvertFrom-Json } catch {} })
}
function Get-LogLines([string]$Name) {
    $f = Join-Path $Root $Name
    if (Test-Path -LiteralPath $f) { return @(Get-Content -LiteralPath $f) } else { return @() }
}
# Output to files, not a pipe: a survivor holding the pipe must not hang the test.
$script:wrapperRuns = 0
function Invoke-Wrapper([string[]]$WrapperArgs) {
    $script:wrapperRuns++
    $out = Join-Path $Root "wrapper$($script:wrapperRuns).out.txt"
    $quoted = @(@('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', $lockScript) + $WrapperArgs | ForEach-Object { if ($_ -match '[\s"]') { '"' + ($_ -replace '"', '\"') + '"' } else { $_ } })
    $t0 = Get-Date
    $p = Start-Process -FilePath $ps -ArgumentList $quoted -NoNewWindow -PassThru -RedirectStandardOutput $out -RedirectStandardError "$out.err"
    $null = $p.Handle
    if (-not $p.WaitForExit(120000)) { Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue; $null = $p.WaitForExit(10000) }
    $text = (@(Get-Content -LiteralPath $out, "$out.err" -ErrorAction SilentlyContinue) -join "`n")
    return [pscustomobject]@{ Code = $p.ExitCode; Out = $text; Seconds = [int]((Get-Date) - $t0).TotalSeconds }
}

# Starts the wrapper without waiting; Wait-Wrapper collects it.
function Start-Wrapper([string[]]$WrapperArgs) {
    $script:wrapperRuns++
    $out = Join-Path $Root "wrapper$($script:wrapperRuns).out.txt"
    $quoted = @(@('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', $lockScript) + $WrapperArgs | ForEach-Object { if ($_ -match '[\s"]') { '"' + ($_ -replace '"', '\"') + '"' } else { $_ } })
    $p = Start-Process -FilePath $ps -ArgumentList $quoted -WindowStyle Hidden -PassThru -RedirectStandardOutput $out -RedirectStandardError "$out.err"
    $null = $p.Handle
    return [pscustomobject]@{ P = $p; Out = $out; T0 = Get-Date }
}
function Wait-Wrapper($w, [int]$Seconds = 90) {
    if (-not $w.P.WaitForExit($Seconds * 1000)) { Stop-Process -Id $w.P.Id -Force -ErrorAction SilentlyContinue; $null = $w.P.WaitForExit(10000) }
    $text = (@(Get-Content -LiteralPath $w.Out, "$($w.Out).err" -ErrorAction SilentlyContinue) -join "`n")
    return [pscustomobject]@{ Code = $w.P.ExitCode; Out = $text; Seconds = [int]((Get-Date) - $w.T0).TotalSeconds }
}
# Starts holder.ps1 in mode hold and waits until it holds the build lock; returns the process.
function Start-BuildHolder([string]$Name) {
    $marker = Join-Path $Root "$Name.held"
    $h = Start-Process -FilePath $ps -WindowStyle Hidden -PassThru -ArgumentList @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "`"$(Join-Path $work 'holder.ps1')`"", "`"$lockScript`"", 'hold', $tag, "`"$marker`"")
    for ($i = 0; $i -lt 60 -and -not (Test-Path -LiteralPath $marker); $i++) { Start-Sleep -Milliseconds 250 }
    if (-not (Test-Path -LiteralPath $marker)) { return $null }
    return $h
}

$results = New-Object System.Collections.Generic.List[object]
function Add-Result([string]$Name, [string[]]$Problems, [string]$Note) {
    $results.Add([pscustomobject]@{ Name = $Name; Ok = ($Problems.Count -eq 0); Problems = $Problems; Note = $Note })
}
$childScript = Join-Path $work 'child.ps1'

try {
    # 1. wrapper-timeout
    $p = @()
    $r = Invoke-Wrapper @('-HoldMinutes', '0.2', $ps, '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', $childScript, $tag)
    if ($r.Code -ne 124) { $p += "exit $($r.Code), expected 124" }
    if ($r.Out -notmatch 'TIMEOUT') { $p += 'no TIMEOUT verdict' }
    if ($r.Out -notmatch "child $tag started its orphan") { $p += "the child's output did not pass through" }
    if ($r.Seconds -lt 10 -or $r.Seconds -gt 60) { $p += "took $($r.Seconds) s for a 12 s limit" }
    if (-not @(Get-LogLines 'timeouts.log' | Where-Object { $_ -match 'wrapper: .*reached its limit' }).Count) { $p += 'no wrapper line in timeouts.log' }
    $sv = @(Get-Survivors); if ($sv.Count) { $p += "survivors: $($sv -join ', ')" }
    if (-not (Test-Free)) { $p += 'lock not free' }
    $rel = @(Get-History | Where-Object { $_.event -eq 'released' -and $_.outcome -eq 'killed-at-limit' -and $_.exit_code -eq 124 })
    if (-not $rel.Count) { $p += 'history has no released event with outcome killed-at-limit and exit 124' }
    Add-Result 'wrapper-timeout' $p "$($r.Seconds) s"

    # 2. normal
    $p = @()
    $timeouts0 = @(Get-LogLines 'timeouts.log').Count; $holds0 = @(Get-LogLines 'holds.log').Count; $hist0 = @(Get-History).Count
    $r = Invoke-Wrapper @('-HoldMinutes', '1', $ps, '-NoProfile', '-Command', "Write-Output 'ok $tag'; exit 3")
    if ($r.Code -ne 3) { $p += "exit $($r.Code), expected 3" }
    if ($r.Out -notmatch "ok $tag") { $p += 'output did not pass through' }
    if (@(Get-LogLines 'timeouts.log').Count -ne $timeouts0) { $p += 'a timeout was logged' }
    if (@(Get-LogLines 'holds.log').Count -ne $holds0 + 1) { $p += 'holds.log did not gain one line' }
    $new = @(Get-History | Select-Object -Skip $hist0)
    $evs = ($new | ForEach-Object { $_.event }) -join ','
    if ($evs -ne 'queued,acquired,released') { $p += "history events $evs" }
    elseif (@($new | Select-Object -ExpandProperty id -Unique).Count -ne 1) { $p += 'history events have different hold ids' }
    elseif ($new[2].exit_code -ne 3 -or $new[2].outcome -ne 'failed' -or $null -eq $new[2].hold_s -or $null -eq $new[1].wait_s) { $p += "released event: $($new[2] | ConvertTo-Json -Compress)" }
    if (-not (Test-Free)) { $p += 'lock not free' }
    Add-Result 'normal' $p "$($r.Seconds) s"

    # 3. nested
    $p = @()
    $res = Join-Path $Root 'nested.json'
    $h = Start-Process -FilePath $ps -WindowStyle Hidden -PassThru -ArgumentList @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "`"$(Join-Path $work 'holder.ps1')`"", "`"$lockScript`"", 'nested', $tag, "`"$res`"")
    if (-not $h.WaitForExit(60000)) { $p += 'holder did not finish in 60 s'; Stop-Process -Id $h.Id -Force -ErrorAction SilentlyContinue }
    if (Test-Path -LiteralPath $res) {
        $j = Get-Content -Raw -LiteralPath $res | ConvertFrom-Json
        if ($j.code -ne 0) { $p += "inner wrapper exit $($j.code)" }
        if ($j.out -notmatch 'held by parent') { $p += 'inner wrapper did not run under the parent hold' }
        if ($j.seconds -gt 30) { $p += "inner wrapper took $([int]$j.seconds) s" }
    } else { $p += 'no result file' }
    if (-not (Test-Free)) { $p += 'lock not free' }
    Add-Result 'nested' $p ''

    # 4. watchdog (and -Status over the limit)
    $p = @()
    $t0 = Get-Date
    $h = Start-Process -FilePath $ps -WindowStyle Hidden -PassThru -ArgumentList @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "`"$(Join-Path $work 'holder.ps1')`"", "`"$lockScript`"", 'ignore', $tag, 'none')
    $held = $false
    for ($i = 0; $i -lt 40 -and -not $held; $i++) {
        Start-Sleep -Milliseconds 500
        $rec = $null; try { $rec = Get-Content -Raw -LiteralPath (Join-Path $Root 'lock') -ErrorAction Stop | ConvertFrom-Json } catch {}
        $held = ($rec -and $rec.pid -eq $h.Id -and $rec.deadline_utc)
    }
    if (-not $held) { $p += 'holder never took the lock' }
    else {
        $wait = ([DateTime]::Parse($rec.deadline_utc).ToUniversalTime() - [DateTime]::UtcNow).TotalSeconds + 2
        if ($wait -gt 0) { Start-Sleep -Seconds ([Math]::Ceiling($wait)) }
        $status = & $ps -NoProfile -ExecutionPolicy Bypass -File $lockScript -Status | Out-String
        if ($status -notmatch 'OVER LIMIT') { $p += "-Status did not flag the holder: $($status.Trim())" }
        if ($status -notmatch 'watchdog pid \d+ running') { $p += '-Status shows no running watchdog' }
    }
    if (-not $h.WaitForExit(60000)) { $p += 'watchdog did not kill the holder within 60 s'; Stop-Process -Id $h.Id -Force -ErrorAction SilentlyContinue }
    $wdSeconds = [int]((Get-Date) - $t0).TotalSeconds
    Start-Sleep -Seconds 3
    $line = @(Get-LogLines 'timeouts.log' | Where-Object { $_ -match "watchdog: pid $($h.Id) " })
    if (-not $line.Count) { $p += 'no watchdog line in timeouts.log' } elseif ($line[-1] -notmatch 'lock free') { $p += "watchdog line: $($line[-1])" }
    if (-not @(Get-History | Where-Object { $_.event -eq 'killed-at-limit' -and $_.pid -eq $h.Id }).Count) { $p += 'history has no killed-at-limit event' }
    $sv = @(Get-Survivors); if ($sv.Count) { $p += "survivors: $($sv -join ', ')" }
    if (-not (Test-Free)) { $p += 'lock not free' }
    Add-Result 'watchdog' $p "$wdSeconds s for a 3 s limit + 15 s grace"

    # 5. step-timeout
    $p = @()
    $res = Join-Path $Root 'step.json'
    $h = Start-Process -FilePath $ps -WindowStyle Hidden -PassThru -ArgumentList @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "`"$(Join-Path $work 'harness.ps1')`"", "`"$lockScript`"", $tag, "`"$res`"")
    if (-not $h.WaitForExit(90000)) { $p += 'harness did not finish in 90 s'; Stop-Process -Id $h.Id -Force -ErrorAction SilentlyContinue }
    if (Test-Path -LiteralPath $res) {
        $j = Get-Content -Raw -LiteralPath $res | ConvertFrom-Json
        if ($j.code -ne 124 -or -not $j.timed_out) { $p += "exit $($j.code), timed out $($j.timed_out)" }
        if (-not (@($j.report) -match 'hung::forever has been running for over 60 seconds').Count) { $p += 'report does not quote the libtest line' }
        if (-not (@($j.report) -match 'last 15 lines').Count) { $p += 'report has no log tail' }
        $stepNote = "$($j.seconds) s, killed $(@($j.killed).Count)"
    } else { $p += 'no result file'; $stepNote = '' }
    $sv = @(Get-Survivors); if ($sv.Count) { $p += "survivors: $($sv -join ', ')" }
    if (-not (Test-Free)) { $p += 'lock not free' }
    Add-Result 'step-timeout' $p $stepNote

    # 6. gpu: separate from the build lock, overlap reported
    $p = @(); $m = $null
    $h = Start-BuildHolder 'gpu-case'
    if (-not $h) { $p += 'holder never took the build lock' }
    else {
        $r = Invoke-Wrapper @('-Gpu', '-HoldMinutes', '1', $ps, '-NoProfile', '-Command', "Start-Sleep -Seconds 3; Write-Output 'gpu $tag'")
        if ($r.Code -ne 0) { $p += "exit $($r.Code)" }
        if ($r.Out -notmatch "gpu $tag") { $p += 'output did not pass through' }
        if ($r.Seconds -gt 10) { $p += "took $($r.Seconds) s: it waited for the build lock" }
        $m = [regex]::Match($r.Out, 'build lock was held by others for (\d+) s')
        if (-not $m.Success) { $p += 'no overlap note' } elseif ([int]$m.Groups[1].Value -lt 2) { $p += "overlap $($m.Groups[1].Value) s, expected >= 2" }
        $gl = @(Get-LogLines 'gpu\holds.log')
        if (-not $gl.Count -or ($gl[-1] -split "`t").Count -ne 7) { $p += 'gpu holds.log has no 7-column line' }
        $status = & $ps -NoProfile -ExecutionPolicy Bypass -File $lockScript -Status | Out-String
        if ($status -notmatch 'gpu_lock: free' -or $status -notmatch 'push_lock: free' -or $status -notmatch 'build_lock: held') { $p += "-Status: $($status.Trim() -replace '\s+', ' ')" }
        if (-not $h.WaitForExit(30000)) { $p += 'holder did not finish'; Stop-Process -Id $h.Id -Force -ErrorAction SilentlyContinue }
    }
    if (-not (Test-Free)) { $p += 'lock not free' }
    Add-Result 'gpu' $p $(if ($m -and $m.Success) { "overlap $($m.Groups[1].Value) s" } else { '' })

    # 7. priority: queued later, runs first
    $p = @()
    $order = Join-Path $Root 'order.txt'
    $h = Start-BuildHolder 'priority-case'
    if (-not $h) { $p += 'holder never took the build lock' }
    else {
        $a = Start-Wrapper @('-HoldMinutes', '1', $ps, '-NoProfile', '-Command', "Add-Content -LiteralPath '$order' -Value ordinary")
        $queued = $false
        for ($i = 0; $i -lt 40 -and -not $queued; $i++) { Start-Sleep -Milliseconds 250; $queued = @(Get-ChildItem -LiteralPath (Join-Path $Root 'queue') -Filter '*.json' -ErrorAction SilentlyContinue).Count -ge 1 }
        $b = Start-Wrapper @('-Priority', '-HoldMinutes', '1', $ps, '-NoProfile', '-Command', "Add-Content -LiteralPath '$order' -Value priority")
        $ra = Wait-Wrapper $a; $rb = Wait-Wrapper $b
        if ($ra.Code -ne 0 -or $rb.Code -ne 0) { $p += "exit $($ra.Code)/$($rb.Code)" }
        if (-not $queued) { $p += 'ordinary waiter never queued' }
        $got = @(Get-Content -LiteralPath $order -ErrorAction SilentlyContinue) -join ','
        if ($got -ne 'priority,ordinary') { $p += "order $got" }
        if ($rb.Out -notmatch '\(priority\)') { $p += 'no (priority) in the acquired line' }
        if (-not $h.WaitForExit(30000)) { $p += 'holder did not finish'; Stop-Process -Id $h.Id -Force -ErrorAction SilentlyContinue }
    }
    if (-not (Test-Free)) { $p += 'lock not free' }
    Add-Result 'priority' $p ''

    # 8. lock-order: a gpu holder asking for the build lock is refused
    $p = @()
    $res = Join-Path $Root 'order.json'
    $h = Start-Process -FilePath $ps -WindowStyle Hidden -PassThru -ArgumentList @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "`"$(Join-Path $work 'holder.ps1')`"", "`"$lockScript`"", 'order', $tag, "`"$res`"")
    if (-not $h.WaitForExit(60000)) { $p += 'holder did not finish in 60 s'; Stop-Process -Id $h.Id -Force -ErrorAction SilentlyContinue }
    $msg = if (Test-Path -LiteralPath $res) { Get-Content -Raw -LiteralPath $res } else { 'no result file' }
    if ($msg -notmatch 'lock order is push -> build -> gpu') { $p += "not refused: $msg" }
    if (-not (Test-Free)) { $p += 'lock not free' }
    Add-Result 'lock-order' $p ''

    # 9. queue-robust: pwsh-shaped records, cleanup of unreadable entries, writes during a pending delete
    $p = @()
    $res = Join-Path $Root 'queuecheck.txt'
    $sl = Start-Process -FilePath $ps -WindowStyle Hidden -PassThru -ArgumentList @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "`"$(Join-Path $work 'sleeper.ps1')`"", $tag)
    $h = Start-Process -FilePath $ps -WindowStyle Hidden -PassThru -ArgumentList @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "`"$(Join-Path $work 'queuecheck.ps1')`"", "`"$lockScript`"", $tag, "`"$res`"", $sl.Id)
    if (-not $h.WaitForExit(60000)) { $p += 'check did not finish in 60 s'; Stop-Process -Id $h.Id -Force -ErrorAction SilentlyContinue }
    Stop-Process -Id $sl.Id -Force -ErrorAction SilentlyContinue
    $lines = if (Test-Path -LiteralPath $res) { @(Get-Content -LiteralPath $res) } else { @('no result file') }
    $p += @($lines | Where-Object { $_ -notmatch '^plain write: ' })
    $qNote = "$(@($lines | Where-Object { $_ -match '^plain write: ' }) -join '')"
    if (-not (Test-Free)) { $p += 'lock not free' }
    Add-Result 'queue-robust' $p $qNote

    # 10. history: the board reads this root
    $p = @()
    $py = Get-Command py -ErrorAction SilentlyContinue
    if (-not $py) { $p += 'py launcher not found' }
    else {
        $boardOut = Join-Path $Root 'board.json'
        & $py.Source -I (Join-Path $PSScriptRoot 'lock_board.py') --json --hours 0 > $boardOut 2> "$boardOut.err"
        try { $b = Get-Content -Raw -LiteralPath $boardOut | ConvertFrom-Json } catch { $b = $null }
        if (-not $b) { $p += "lock_board.py --json failed: $((Get-Content -Raw -LiteralPath "$boardOut.err" -ErrorAction SilentlyContinue))" }
        else {
            $free = @($b.locks | Where-Object { $_.status -eq 'free' }).Count
            if ($free -ne 3) { $p += "$free of 3 locks free on the board" }
            if (-not @($b.history | Where-Object { $_.outcome -eq 'failed' -and $_.exit_code -eq 3 }).Count) { $p += 'board has no failed row with exit 3' }
            $killed = @($b.history | Where-Object { $_.outcome -eq 'killed-at-limit' }).Count
            if ($killed -lt 2) { $p += "board has $killed killed-at-limit rows, expected 2 (wrapper, watchdog)" }
            $open = @($b.history | Where-Object { $_.outcome -in 'holding', 'queued' }).Count
            if ($open) { $p += "board shows $open holds as still open" }
            $boardNote = "$(@($b.history).Count) rows"
        }
    }
    Add-Result 'history' $p $boardNote
} finally {
    # Only processes this test started (tagged), and only the watchdogs of its own root.
    foreach ($x in @(Get-Tagged) + @(Get-TestWatchdogs)) { Stop-Process -Id $x.ProcessId -Force -ErrorAction SilentlyContinue }
}

$failed = @($results | Where-Object { -not $_.Ok })
$parts = @($results | ForEach-Object { if ($_.Ok) { "$($_.Name) ok$(if ($_.Note) { " ($($_.Note))" })" } else { "$($_.Name) FAIL ($($_.Problems -join '; '))" } })
$verdict = if ($failed.Count) { 'FAIL' } else { 'PASS' }
"build_lock_test: $verdict $($results.Count - $failed.Count)/$($results.Count): $($parts -join ', '); root $Root" | Tee-Object -FilePath (Join-Path $Root 'verdict.txt')
exit $(if ($failed.Count) { 1 } else { 0 })
