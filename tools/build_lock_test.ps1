<#
.SYNOPSIS
Self-test of the build lock's hold limit (tools\build_lock.ps1) against a private lock root; prints one verdict line.

.DESCRIPTION
Sets GRID_BUILD_LOCK_ROOT to a new folder (-Root, default a new folder in %TEMP%), so the real
lock in C:\cargo-build\build-lock and its holders are never touched, and runs twenty-one cases with
dummy PowerShell processes that carry a unique tag in their command line (the survivor check and
the final cleanup look only at those):

  wrapper-timeout  build_lock.ps1 -HoldMinutes 0.5 with a child that starts a grandchild through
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
                   Remove-BuildLockFile neither throws on that entry nor on a missing file.
  history          history.jsonl: the normal case wrote queued, acquired and released (exit 3,
                   outcome failed) under one hold id; the wrapper timeout released with outcome
                   killed-at-limit (exit 124); the watchdog wrote a killed-at-limit event; and
                   tools\lock_board.py --json on this root shows those outcomes and three free
                   locks.

The build-slot cases inject the local time (GRID_BUILD_LOCK_TEST_NOW; cases 1-10 run at a day
time) and the commit headroom (GRID_BUILD_LOCK_TEST_HEADROOM_GIB, 100 GiB unless a case lowers it):

  slots            by day a second build waiter waits for the one slot; at night two holders
                   hold at once, -Status shows mode night-auto and both holders, a third waits.
  memory-guard     at 5 GiB headroom the first slot is taken at once, a second build waits with
                   the memory-guard reason until the holder ends.
  exclusive        -Gpu -Exclusive behind a night holder waits for it, then holds every slot
                   file (lock.2 is busy inside it); a waiter queued behind runs after it.
  night-switch     -Night on -Hours 1 gives night-manual and expires; -Night on -Slots 3 lasts to
                   the next 12:00; -Slots 4 is refused; -Night off inside the window gives day
                   until 12:00 and the next night is automatic again; a live Enter-BuildLockSingle
                   (build_seed) holds the lock at 1 slot, a dead one does not.
  stale-slot       a dead pid's record in lock.2 is taken over (dead-holder-cleared, file lock.2).
  pass-old         an old-version queue entry (no lock_format/all_slots) at the front: a new
                   waiter behind it takes slot 2 while slot 1 is held, and by day (slot 1 free,
                   the old waiter still first) does not take slot 1.
  checkout-cap     one build-lock queue entry per git checkout: with an entry of a checkout in
                   the queue, an ordinary waiter from a subfolder of it waits outside the queue
                   (no entry) and runs once the twin is gone; a -Priority waiter of the same
                   checkout queues and runs at once; Get-BuildLockCheckout finds a .git folder
                   or file upward and nothing outside a checkout.
  exclusive-gpu-busy  while another run holds the gpu, -Gpu -Exclusive waits in the gpu queue and
                   an ordinary build queued after it runs at once; the exclusive run then takes
                   the build slots and the gpu within 10 s of each other.
  exclusive-old-client  a process that keeps the build lock while it waits for the gpu behind an
                   exclusive request (an older copy of the script) passes it; both finish.
  gpu-yield        a push gate's reservation: a gpu run with a limit above 10 min lets that gate go
                   first, a short run passes, a second gate does not hold the same run again, and
                   reservations of dead processes and expired ones count for nothing.
  own-gate         a build waits outside the queue while push_main of its own checkout runs; a
                   -Priority build there and a build of another checkout run at once.
  exclusive-drain  an exclusive run that is first for the gpu waits for a running build: a short gpu
                   run queued after it passes, a long one does not, and the exclusive run is next.
  quiet            -Quiet on: 1 build slot in the night window, long and exclusive gpu runs wait and
                   say why, a short one runs; -Quiet off lets them go on; it expires by itself.

About 5 min in one piece. -Part limits (cases 1-10) and -Part slots (cases 11-23) are independent
and can run at the same time, each with its own root. Exit code 0 when every case passed.

    powershell -NoProfile -ExecutionPolicy Bypass -File tools\build_lock_test.ps1 [-Part all|limits|slots] [-Root DIR]
#>
param([string]$Root, [ValidateSet('all', 'limits', 'slots')][string]$Part = 'all')
$ErrorActionPreference = 'Stop'
if (-not $Root) { $Root = Join-Path ([IO.Path]::GetTempPath()) ('build-lock-test-{0}-{1}' -f (Get-Date -Format 'yyyyMMdd-HHmmss'), $PID) }
$Root = [IO.Path]::GetFullPath($Root)
New-Item -ItemType Directory -Force -Path $Root | Out-Null
$env:GRID_BUILD_LOCK_ROOT = $Root
foreach ($v in 'GRID_BUILD_LOCK', 'GRID_GPU_LOCK', 'GRID_PUSH_LOCK', 'GRID_GPU_LOCK_ROOT', 'GRID_PUSH_LOCK_ROOT') { Remove-Item "Env:\$v" -ErrorAction SilentlyContinue }
$lockScript = Join-Path $PSScriptRoot 'build_lock.ps1'
# Build slots: the clock and the commit headroom are injected (honoured only under
# GRID_BUILD_LOCK_ROOT). Cases 1-10 run at a day clock (one slot) whatever the real time is.
$dayClock = '2026-12-10T15:00:00'; $nightClock = '2026-12-11T03:00:00'
$env:GRID_BUILD_LOCK_TEST_NOW = $dayClock
$env:GRID_BUILD_LOCK_TEST_HEADROOM_GIB = '100'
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
    # Holds the build lock for 25 s (long enough for a second holder to start on a loaded PC,
    # where a new PowerShell took up to 45 s); $Result is the marker written once it holds.
    $lock = Enter-BuildLock -Purpose "test hold $Tag" -HoldMinutes 1
    [IO.File]::WriteAllText($Result, 'held')
    Start-Sleep -Seconds 25
    Exit-BuildLock $lock
} elseif ($Mode -eq 'oldclient') {
    # Build lock first, then the gpu once somebody queues for it, as -Exclusive did before 22 December 2026. Its 12 minutes keep it from passing as a short run.
    $lock = Enter-BuildLock -Purpose "test oldclient $Tag" -HoldMinutes 2
    [IO.File]::WriteAllText($Result, 'held')
    $gq = Join-Path $env:GRID_BUILD_LOCK_ROOT 'gpu\queue'
    for ($i = 0; $i -lt 240 -and -not @(Get-ChildItem -LiteralPath $gq -Filter '*.json' -ErrorAction SilentlyContinue).Count; $i++) { Start-Sleep -Milliseconds 250 }
    Start-Sleep -Seconds 4
    try {
        $g = Enter-BuildLock -Kind gpu -Purpose "test oldclient gpu $Tag" -HoldMinutes 12 -TimeoutMinutes 1
        Add-Content -LiteralPath "$Result.order" -Value old
        Exit-BuildLock $g
    } catch { Add-Content -LiteralPath "$Result.order" -Value "old-failed" }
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
# A build_seed stand-in: Enter-BuildLockSingle, then a marker, then sleep (case night-switch).
Set-Content -LiteralPath (Join-Path $work 'single.ps1') -Encoding ascii -Value @'
param([string]$LockScript, [string]$Tag, [string]$Marker)
. $LockScript
$null = Enter-BuildLockSingle "seed $Tag"
[IO.File]::WriteAllText($Marker, 'single')
Start-Sleep -Seconds 600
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
# Several waiters delete the same stale entry: neither a delete during a pending delete nor one
# of a file that is already gone may throw under ErrorActionPreference Stop (the 10 December race).
$ErrorActionPreference = 'Stop'
$ri = 'no throw'
try { Remove-Item -LiteralPath $entry -Force -ErrorAction SilentlyContinue } catch { $ri = "threw: $($_.Exception.GetType().Name)" }
try { $null = Remove-BuildLockFile $entry } catch { $p += "Remove-BuildLockFile threw during a pending delete: $($_.Exception.Message)" }
try { if (Remove-BuildLockFile "$entry.gone") { $p += 'Remove-BuildLockFile reported removing a missing file' } } catch { $p += "Remove-BuildLockFile threw on a missing file: $($_.Exception.Message)" }
$ErrorActionPreference = 'Continue'
$plain = 'succeeded'
try { [IO.File]::WriteAllText($entry, '{}') } catch { $e = $_.Exception; if ($e.InnerException) { $e = $e.InnerException }; $plain = $e.GetType().Name }
if ($plain -eq 'succeeded') { $p += 'control: plain write during a pending delete succeeded (the race no longer reproduces)' }
try { Write-BuildLockEntry $entry '{"ok":1}' } catch { $p += "Write-BuildLockEntry failed: $($_.Exception.Message)" }
if ((Get-Content -Raw -LiteralPath $entry -ErrorAction SilentlyContinue) -notmatch 'ok') { $p += 'entry not written' }
$null = $holder.WaitForExit(10000)
Remove-Item -LiteralPath $entry, $marker -Force -ErrorAction SilentlyContinue
[IO.File]::WriteAllText($Result, (@($p) + "plain write: $plain; Remove-Item during a pending delete: $ri") -join "`n")
'@
# The prepush step runner on a hung fake test.
Set-Content -LiteralPath (Join-Path $work 'harness.ps1') -Encoding ascii -Value @'
param([string]$LockScript, [string]$Tag, [string]$Result)
. $LockScript
$lock = Enter-BuildLock -Purpose "test step-timeout $Tag" -HoldMinutes 2
$log = Join-Path (Split-Path $Result) 'step.log'
$r = Invoke-BuildLockCmdLine "`"$PSHOME\powershell.exe`" -NoProfile -ExecutionPolicy Bypass -File `"$PSScriptRoot\faketest.ps1`" $Tag > `"$log`" 2>&1" (Get-Date).AddSeconds(30)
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
function Get-Status { return (& $ps -NoProfile -ExecutionPolicy Bypass -File $lockScript -Status | Out-String) }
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
    # Up to 60 s: under a loaded machine a new PowerShell with its Add-Type compiles took 45 s.
    for ($i = 0; $i -lt 240 -and -not (Test-Path -LiteralPath $marker); $i++) { Start-Sleep -Milliseconds 250 }
    if (-not (Test-Path -LiteralPath $marker)) { return $null }
    return $h
}

$results = New-Object System.Collections.Generic.List[object]
function Add-Result([string]$Name, [string[]]$Problems, [string]$Note) {
    $results.Add([pscustomobject]@{ Name = $Name; Ok = ($Problems.Count -eq 0); Problems = $Problems; Note = $Note })
}
$childScript = Join-Path $work 'child.ps1'

try {
    if ($Part -ne 'slots') {
    # 1. wrapper-timeout
    $p = @()
    # 30 s: on a loaded machine the child's PowerShell needed more than 12 s before its first line.
    $r = Invoke-Wrapper @('-HoldMinutes', '0.5', $ps, '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', $childScript, $tag)
    if ($r.Code -ne 124) { $p += "exit $($r.Code), expected 124" }
    if ($r.Out -notmatch 'TIMEOUT') { $p += 'no TIMEOUT verdict' }
    if ($r.Out -notmatch "child $tag started its orphan") { $p += "the child's output did not pass through" }
    if ($r.Seconds -lt 28 -or $r.Seconds -gt 80) { $p += "took $($r.Seconds) s for a 30 s limit" }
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
    for ($i = 0; $i -lt 120 -and -not $held; $i++) {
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
    # The watchdog writes its line and event after the kill: 3 s were too short on a loaded machine.
    for ($i = 0; $i -lt 60; $i++) {
        Start-Sleep -Milliseconds 500
        $line = @(Get-LogLines 'timeouts.log' | Where-Object { $_ -match "watchdog: pid $($h.Id) " })
        if ($line.Count -and @(Get-History | Where-Object { $_.event -eq 'killed-at-limit' -and $_.pid -eq $h.Id }).Count) { break }
    }
    if (-not $line.Count) { $p += 'no watchdog line in timeouts.log' } elseif ($line[-1] -notmatch 'lock free') { $p += "watchdog line: $($line[-1])" }
    if (-not @(Get-History | Where-Object { $_.event -eq 'killed-at-limit' -and $_.pid -eq $h.Id }).Count) { $p += 'history has no killed-at-limit event' }
    $sv = @(Get-Survivors); if ($sv.Count) { $p += "survivors: $($sv -join ', ')" }
    if (-not (Test-Free)) { $p += 'lock not free' }
    Add-Result 'watchdog' $p "$wdSeconds s for a 3 s limit + 15 s grace"

    # 5. step-timeout
    $p = @()
    $res = Join-Path $Root 'step.json'
    $h = Start-Process -FilePath $ps -WindowStyle Hidden -PassThru -ArgumentList @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "`"$(Join-Path $work 'harness.ps1')`"", "`"$lockScript`"", $tag, "`"$res`"")
    if (-not $h.WaitForExit(120000)) { $p += 'harness did not finish in 120 s'; Stop-Process -Id $h.Id -Force -ErrorAction SilentlyContinue }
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
        # That it did not wait shows below (the build lock was held during its run), not in the time:
        # on a loaded machine this 3 s command took 14 s.
        $m = [regex]::Match($r.Out, 'build lock was held by others for (\d+) s')
        if (-not $m.Success) { $p += 'no overlap note' } elseif ([int]$m.Groups[1].Value -lt 2) { $p += "overlap $($m.Groups[1].Value) s, expected >= 2" }
        $gl = @(Get-LogLines 'gpu\holds.log')
        if (-not $gl.Count -or ($gl[-1] -split "`t").Count -ne 7) { $p += 'gpu holds.log has no 7-column line' }
        $status = & $ps -NoProfile -ExecutionPolicy Bypass -File $lockScript -Status | Out-String
        if ($status -notmatch 'gpu_lock: free' -or $status -notmatch 'push_lock: free' -or $status -notmatch 'build_lock: held') { $p += "-Status: $($status.Trim() -replace '\s+', ' ')" }
        if (-not $h.WaitForExit(60000)) { $p += 'holder did not finish'; Stop-Process -Id $h.Id -Force -ErrorAction SilentlyContinue }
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
        if (-not $h.WaitForExit(60000)) { $p += 'holder did not finish'; Stop-Process -Id $h.Id -Force -ErrorAction SilentlyContinue }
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

    # ---- build slots (night mode). The clock and the commit headroom are injected. ----
    }
    if ($Part -ne 'limits') {
    # 11. slots: one build holder by day, two at night; the third waits for a slot
    $p = @(); $note = ''
    $env:GRID_BUILD_LOCK_TEST_NOW = $dayClock
    $h = Start-BuildHolder 'day-one'
    if (-not $h) { $p += 'day holder never took the build lock' }
    else {
        $r = Invoke-Wrapper @('-HoldMinutes', '1', $ps, '-NoProfile', '-Command', "Write-Output 'day2 $tag'")
        if ($r.Code -ne 0 -or $r.Out -notmatch "day2 $tag") { $p += "day waiter exit $($r.Code)" }
        if ($r.Out -notmatch 'day: 1 of 1 slot\(s\) held' -or $r.Seconds -lt 4) { $p += "day waiter did not wait for the one slot ($($r.Seconds) s)" }
        if (-not $h.WaitForExit(60000)) { $p += 'day holder did not finish'; Stop-Process -Id $h.Id -Force -ErrorAction SilentlyContinue }
    }
    $env:GRID_BUILD_LOCK_TEST_NOW = $nightClock
    $t0 = Get-Date
    $h1 = Start-BuildHolder 'night-a'; $h2 = if ($h1) { Start-BuildHolder 'night-b' } else { $null }
    $both = [int]((Get-Date) - $t0).TotalSeconds
    if (-not $h1 -or -not $h2) { $p += 'two night holders did not both get a slot' }
    else {
        # -Status must list both at once: a second holder that had waited would be alone here. The
        # time says nothing (25 s without any wait on a loaded machine).
        $st = Get-Status
        if ($st -notmatch 'build_lock: mode night-auto, 2 slot') { $p += "-Status mode: $(($st -split "`n")[0].Trim())" }
        if (@([regex]::Matches($st, 'build_lock: held by')).Count -ne 2 -or $st -notmatch '\[slot 2\]') { $p += "-Status does not list two holders: $($st.Trim() -replace '\s+', ' ')" }
        $r = Invoke-Wrapper @('-HoldMinutes', '1', $ps, '-NoProfile', '-Command', "Write-Output 'third $tag'")
        if ($r.Code -ne 0 -or $r.Out -notmatch "third $tag") { $p += "third waiter exit $($r.Code)" }
        if ($r.Out -notmatch 'night-auto: 2 of 2 slot\(s\) held' -or $r.Seconds -lt 3) { $p += "third waiter did not wait for a slot ($($r.Seconds) s)" }
        foreach ($x in $h1, $h2) { if (-not $x.WaitForExit(60000)) { $p += 'night holder did not finish'; Stop-Process -Id $x.Id -Force -ErrorAction SilentlyContinue } }
        $note = "both night holders after $both s"
    }
    if (-not (Test-Free)) { $p += 'lock not free' }
    Add-Result 'slots' $p $note

    # 12. memory-guard: low headroom keeps the 2nd slot closed; the first slot is never gated
    $p = @()
    $env:GRID_BUILD_LOCK_TEST_HEADROOM_GIB = '5'
    $r = Invoke-Wrapper @('-HoldMinutes', '1', $ps, '-NoProfile', '-Command', "Write-Output 'first $tag'")
    if ($r.Code -ne 0 -or $r.Seconds -gt 25) { $p += "first slot was gated: exit $($r.Code) after $($r.Seconds) s" }
    $h = Start-BuildHolder 'mem-a'
    if (-not $h) { $p += 'holder never took the build lock' }
    else {
        $r = Invoke-Wrapper @('-HoldMinutes', '1', $ps, '-NoProfile', '-Command', "Write-Output 'second $tag'")
        if ($r.Code -ne 0) { $p += "second exit $($r.Code)" }
        if ($r.Out -notmatch 'commit headroom 5[.,]0 GiB < \d+ GiB \(memory guard\)') { $p += 'no memory-guard wait line' }
        if ($r.Seconds -lt 4) { $p += "second ran after $($r.Seconds) s beside the holder" }
        if (-not $h.WaitForExit(60000)) { $p += 'holder did not finish'; Stop-Process -Id $h.Id -Force -ErrorAction SilentlyContinue }
    }
    $env:GRID_BUILD_LOCK_TEST_HEADROOM_GIB = '100'
    if (-not (Test-Free)) { $p += 'lock not free' }
    Add-Result 'memory-guard' $p ''

    # 13. exclusive: -Gpu -Exclusive waits for every build slot; a later waiter waits behind it
    $p = @()
    $order = Join-Path $Root 'order-excl.txt'
    $h = Start-BuildHolder 'excl-a'
    if (-not $h) { $p += 'holder never took the build lock' }
    else {
        $probe = "try { [IO.File]::Open('$(Join-Path $Root 'lock.2')', 'Open', 'ReadWrite', 'Read').Close(); Write-Output 'lock2 free' } catch { Write-Output 'lock2 busy' }; Add-Content -LiteralPath '$order' -Value exclusive"
        $x = Start-Wrapper @('-Gpu', '-Exclusive', '-HoldMinutes', '1', $ps, '-NoProfile', '-Command', $probe)
        $queued = $false
        for ($i = 0; $i -lt 40 -and -not $queued; $i++) { Start-Sleep -Milliseconds 250; $queued = @(Get-ChildItem -LiteralPath (Join-Path $Root 'queue') -Filter '*.json' -ErrorAction SilentlyContinue).Count -ge 1 }
        $y = Start-Wrapper @('-HoldMinutes', '1', $ps, '-NoProfile', '-Command', "Add-Content -LiteralPath '$order' -Value ordinary")
        $rx = Wait-Wrapper $x; $ry = Wait-Wrapper $y
        if ($rx.Code -ne 0 -or $ry.Code -ne 0) { $p += "exit $($rx.Code)/$($ry.Code)" }
        if (-not $queued) { $p += 'exclusive waiter never queued' }
        $got = @(Get-Content -LiteralPath $order -ErrorAction SilentlyContinue) -join ','
        if ($got -ne 'exclusive,ordinary') { $p += "order $got" }
        if ($rx.Out -notmatch 'all-slots request waits for 1 held slot') { $p += 'exclusive did not wait for the held slot' }
        if ($rx.Out -notmatch 'lock2 busy' -or $rx.Out -notmatch 'all build slots') { $p += 'exclusive did not hold every slot' }
        if ($ry.Out -notmatch 'behind an all-slots request') { $p += 'ordinary waiter did not wait behind the exclusive request' }
        if (-not $h.WaitForExit(60000)) { $p += 'holder did not finish'; Stop-Process -Id $h.Id -Force -ErrorAction SilentlyContinue }
    }
    if (-not (Test-Free)) { $p += 'lock not free' }
    Add-Result 'exclusive' $p ''

    # 14. night-switch: -Night on/off, expiry, the automatic window, a build outside the lock
    $p = @()
    $env:GRID_BUILD_LOCK_TEST_NOW = $dayClock
    $r = Invoke-Wrapper @('-Night', 'on', '-Hours', '1')
    if ($r.Code -ne 0 -or $r.Out -notmatch 'night mode on, 2 build slot\(s\) until 2026-12-10 16:00') { $p += "-Night on -Hours 1: exit $($r.Code) $($r.Out.Trim())" }
    if ((Get-Status) -notmatch 'mode night-manual, 2 slot') { $p += 'not night-manual after -Night on' }
    $env:GRID_BUILD_LOCK_TEST_NOW = '2026-12-10T16:30:00'
    if ((Get-Status) -notmatch 'mode day, 1 slot') { $p += 'override did not expire' }
    $env:GRID_BUILD_LOCK_TEST_NOW = '2026-12-10T15:00:00'
    $r = Invoke-Wrapper @('-Night', 'on', '-Slots', '3')
    if ($r.Code -ne 0 -or $r.Out -notmatch '3 build slot\(s\) until 2026-12-11 12:00') { $p += "-Night on -Slots 3: exit $($r.Code) $($r.Out.Trim())" }
    $r = Invoke-Wrapper @('-Night', 'on', '-Slots', '4')
    if ($r.Code -eq 0 -or $r.Out -notmatch 'over the\s+maximum of 3') { $p += "-Slots 4 accepted (exit $($r.Code))" }
    $env:GRID_BUILD_LOCK_TEST_NOW = '2026-12-11T03:00:00'
    $r = Invoke-Wrapper @('-Night', 'off')
    if ($r.Code -ne 0 -or $r.Out -notmatch 'stays off until 2026-12-11 12:00') { $p += "-Night off: exit $($r.Code) $($r.Out.Trim())" }
    if ((Get-Status) -notmatch 'mode day, 1 slot.*night mode off') { $p += '-Night off did not end night mode inside the window' }
    $env:GRID_BUILD_LOCK_TEST_NOW = '2026-12-11T11:59:00'
    if ((Get-Status) -notmatch 'mode day, 1 slot') { $p += 'automatic window came back after -Night off' }
    $env:GRID_BUILD_LOCK_TEST_NOW = '2026-12-12T01:00:00'
    if ((Get-Status) -notmatch 'mode night-auto, 2 slot\(s\) until 2026-12-12 12:00') { $p += 'automatic window missing the next night' }
    # Enter-BuildLockSingle (build_seed.ps1) in a live process holds the lock at 1 slot; a dead one does not.
    $marker = Join-Path $Root 'single.marker'
    $sl = Start-Process -FilePath $ps -WindowStyle Hidden -PassThru -ArgumentList @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "`"$(Join-Path $work 'single.ps1')`"", "`"$lockScript`"", $tag, "`"$marker`"")
    for ($i = 0; $i -lt 60 -and -not (Test-Path -LiteralPath $marker); $i++) { Start-Sleep -Milliseconds 250 }
    if ((Get-Status) -notmatch 'mode day, 1 slot.*held at 1 slot') { $p += 'a live build_seed record did not hold the lock at 1 slot' }
    Stop-Process -Id $sl.Id -Force -ErrorAction SilentlyContinue; $null = $sl.WaitForExit(10000)
    if ((Get-Status) -notmatch 'mode night-auto, 2 slot') { $p += 'a dead build_seed record still holds the lock at 1 slot' }
    Remove-Item -LiteralPath (Join-Path $Root 'single') -Recurse -Force -ErrorAction SilentlyContinue
    Remove-Item -LiteralPath (Join-Path $Root 'night.json') -Force -ErrorAction SilentlyContinue
    $env:GRID_BUILD_LOCK_TEST_NOW = $nightClock
    Add-Result 'night-switch' $p ''

    # 15. stale-slot: a dead holder's record in lock.2 is taken over
    $p = @()
    $h = Start-BuildHolder 'stale-a'
    if (-not $h) { $p += 'holder never took the build lock' }
    else {
        $dead = 999999; while (Get-Process -Id $dead -ErrorAction SilentlyContinue) { $dead++ }
        [IO.File]::WriteAllText((Join-Path $Root 'lock.2'), (@{ id = "build-$dead-1"; pid = $dead; pid_start = '2026-12-01T00:00:00.0000000Z'; purpose = "dead slot $tag"; started_utc = [DateTime]::UtcNow.AddMinutes(-5).ToString('o') } | ConvertTo-Json -Compress))
        $r = Invoke-Wrapper @('-HoldMinutes', '1', $ps, '-NoProfile', '-Command', "Write-Output 'reclaim $tag'")
        if ($r.Code -ne 0 -or $r.Seconds -gt 25) { $p += "exit $($r.Code) after $($r.Seconds) s" }
        if ($r.Out -notmatch "previous holder pid $dead .* of lock\.2 is gone" -or $r.Out -notmatch 'slot 2 of 2') { $p += 'did not take over lock.2' }
        if (-not @(Get-History | Where-Object { $_.event -eq 'dead-holder-cleared' -and $_.file -eq 'lock.2' -and "$($_.pid)" -eq "$dead" }).Count) { $p += 'no dead-holder-cleared event for lock.2' }
        if (-not $h.WaitForExit(60000)) { $p += 'holder did not finish'; Stop-Process -Id $h.Id -Force -ErrorAction SilentlyContinue }
    }
    if (-not (Test-Free)) { $p += 'lock not free' }
    Add-Result 'stale-slot' $p ''

    # 16. pass-old: an old-version waiter at the front (no lock_format/all_slots) only takes
    # slot 1; a new waiter behind it takes slot 2 while slot 1 is held, and leaves slot 1 alone.
    $p = @()
    $h = Start-BuildHolder 'pass-old-a'
    if (-not $h) { $p += 'holder never took the build lock' }
    else {
        $sl = Start-Process -FilePath $ps -WindowStyle Hidden -PassThru -ArgumentList @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "`"$(Join-Path $work 'sleeper.ps1')`"", $tag)
        $oldEntry = Join-Path $Root ('queue\{0:D19}-{1}.json' -f ([DateTime]::UtcNow.Ticks - 10000000), $sl.Id)
        [IO.File]::WriteAllText($oldEntry, (@{ id = "build-$($sl.Id)-1"; pid = $sl.Id; purpose = "old client $tag"; kind = 'build'; priority = $false; queued_utc = [DateTime]::UtcNow.ToString('o') } | ConvertTo-Json -Compress))
        $r = Invoke-Wrapper @('-HoldMinutes', '1', $ps, '-NoProfile', '-Command', "Write-Output 'passed $tag'")
        if ($r.Code -ne 0 -or $r.Out -notmatch "passed $tag") { $p += "exit $($r.Code)" }
        if ($r.Seconds -gt 25) { $p += "waited $($r.Seconds) s behind the old-version waiter" }
        if ($r.Out -notmatch 'slot 2 of 2 .*past 1 old-version waiter') { $p += "did not take slot 2 past the old waiter: $(($r.Out -split "`n" | Select-String 'acquired') -join ' ')" }
        if (-not (Test-Path -LiteralPath $oldEntry)) { $p += 'the old waiter lost its queue entry' }
        if (-not $h.WaitForExit(60000)) { $p += 'holder did not finish'; Stop-Process -Id $h.Id -Force -ErrorAction SilentlyContinue }
        # With slot 1 free and the old waiter still at the front, a new waiter must not take slot 1.
        $env:GRID_BUILD_LOCK_TEST_NOW = $dayClock
        $w = Start-Wrapper @('-HoldMinutes', '1', $ps, '-NoProfile', '-Command', "Write-Output 'tookone $tag'")
        $rw = Wait-Wrapper $w 15
        if ($rw.Out -match "(?m)^tookone $tag") { $p += 'by day a new waiter took slot 1 from the old-version waiter at the front' }
        $env:GRID_BUILD_LOCK_TEST_NOW = $nightClock
        Stop-Process -Id $sl.Id -Force -ErrorAction SilentlyContinue; $null = $sl.WaitForExit(10000)
        Remove-Item -LiteralPath $oldEntry -Force -ErrorAction SilentlyContinue
    }
    if (-not (Test-Free)) { $p += 'lock not free' }
    Add-Result 'pass-old' $p ''

    # 17. checkout-cap: one build-lock queue entry per git checkout. A live entry of checkout
    # $co sits in the queue; an ordinary waiter from $co waits outside the queue until it
    # leaves, a -Priority waiter from $co queues and runs at once. Get-BuildLockCheckout finds
    # a checkout from a subfolder, by a .git folder or a .git file (a worktree), and none here.
    $p = @()
    $env:GRID_BUILD_LOCK_TEST_NOW = $dayClock
    $co = Join-Path $Root 'cap-checkout'; $co2 = Join-Path $Root 'cap-worktree'
    New-Item -ItemType Directory -Force -Path (Join-Path $co '.git'), (Join-Path $co 'sub'), $co2 | Out-Null
    Set-Content -LiteralPath (Join-Path $co2 '.git') -Value 'gitdir: elsewhere'
    $found = @(& $ps -NoProfile -ExecutionPolicy Bypass -Command ". '$lockScript'; foreach (`$x in '$co\sub', '$co2', '$Root') { '[' + (Get-BuildLockCheckout `$x) + ']' }")
    $want = @("[$co]", "[$co2]", '[]')
    if (($found -join '|') -ne ($want -join '|')) { $p += "Get-BuildLockCheckout gave $($found -join ' ')" }
    $sl = Start-Process -FilePath $ps -WindowStyle Hidden -PassThru -ArgumentList @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "`"$(Join-Path $work 'sleeper.ps1')`"", $tag)
    $twin = Join-Path $Root ('queue\{0:D19}-{1}.json' -f ([DateTime]::UtcNow.Ticks - 10000000), $sl.Id)
    [IO.File]::WriteAllText($twin, (@{ id = "build-$($sl.Id)-1"; pid = $sl.Id; purpose = "cap twin $tag"; kind = 'build'; priority = $false; lock_format = 2; all_slots = $false
        worktree = $co; checkout = $co; queued_utc = [DateTime]::UtcNow.ToString('o') } | ConvertTo-Json -Compress))
    Set-Location -LiteralPath (Join-Path $co 'sub')
    try {
        $b = Start-Wrapper @('-HoldMinutes', '1', $ps, '-NoProfile', '-Command', "Write-Output 'capb $tag'")
        $rp = Invoke-Wrapper @('-Priority', '-HoldMinutes', '1', $ps, '-NoProfile', '-Command', "Write-Output 'capp $tag'")
    } finally { Set-Location -LiteralPath $Root }
    if ($rp.Code -ne 0 -or $rp.Out -notmatch "capp $tag") { $p += "priority waiter of the checkout: exit $($rp.Code)" }
    $outside = $false
    for ($i = 0; $i -lt 120 -and -not $outside; $i++) { Start-Sleep -Milliseconds 250; $outside = (@(Get-Content -LiteralPath $b.Out -ErrorAction SilentlyContinue) -join "`n") -match 'outside the queue: this checkout already has a queued build' }
    if (-not $outside) { $p += 'the second waiter of the checkout did not wait outside the queue' }
    $inQueue = @(Get-ChildItem -LiteralPath (Join-Path $Root 'queue') -Filter "*-$($b.P.Id).json" -ErrorAction SilentlyContinue).Count
    if ($inQueue) { $p += 'the second waiter of the checkout has a queue entry while its twin is queued' }
    Stop-Process -Id $sl.Id -Force -ErrorAction SilentlyContinue; $null = $sl.WaitForExit(10000)
    $rb = Wait-Wrapper $b 60
    if ($rb.Code -ne 0 -or $rb.Out -notmatch "(?m)^capb $tag") { $p += "after the twin left, the waiter did not run (exit $($rb.Code))" }
    Remove-Item -LiteralPath $twin -Force -ErrorAction SilentlyContinue
    if (-not (Test-Free)) { $p += 'lock not free' }
    Add-Result 'checkout-cap' $p ''

    # 23. own-gate: a build waits outside the queue while the push lock is held from its checkout;
    # a -Priority one (the gate's own) and one of another checkout run at once.
    $p = @()
    $pushDir = Join-Path $Root 'push'; New-Item -ItemType Directory -Force -Path $pushDir | Out-Null
    $sl = Start-Process -FilePath $ps -WindowStyle Hidden -PassThru -ArgumentList @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "`"$(Join-Path $work 'sleeper.ps1')`"", $tag)
    [IO.File]::WriteAllText((Join-Path $pushDir 'lock'), (@{ id = "push-$($sl.Id)-1"; pid = $sl.Id; purpose = "own gate $tag"; kind = 'push'; lock_format = 2; worktree = $co; checkout = $co } | ConvertTo-Json -Compress))
    Set-Location -LiteralPath (Join-Path $co 'sub')
    try {
        $b = Start-Wrapper @('-HoldMinutes', '1', $ps, '-NoProfile', '-Command', "Write-Output 'gateb $tag'")
        $rp = Invoke-Wrapper @('-Priority', '-HoldMinutes', '1', $ps, '-NoProfile', '-Command', "Write-Output 'gatep $tag'")
        Set-Location -LiteralPath $co2
        $ro = Invoke-Wrapper @('-HoldMinutes', '1', $ps, '-NoProfile', '-Command', "Write-Output 'gateo $tag'")
    } finally { Set-Location -LiteralPath $Root }
    if ($rp.Out -notmatch "(?m)^gatep $tag" -or $ro.Out -notmatch "(?m)^gateo $tag") { $p += "priority or foreign build did not run (exit $($rp.Code)/$($ro.Code))" }
    $outside = $false
    for ($i = 0; $i -lt 120 -and -not $outside; $i++) { Start-Sleep -Milliseconds 250; $outside = (@(Get-Content -LiteralPath $b.Out -ErrorAction SilentlyContinue) -join "`n") -match 'a gate of this checkout is running' }
    if (-not $outside) { $p += 'the build did not wait for the gate of its checkout' }
    if ($b.P.HasExited) { $p += 'the build ran beside the gate' }
    Stop-Process -Id $sl.Id -Force -ErrorAction SilentlyContinue; $null = $sl.WaitForExit(10000)
    $rb = Wait-Wrapper $b 60
    if ($rb.Code -ne 0 -or $rb.Out -notmatch "(?m)^gateb $tag") { $p += "after the gate ended, the build did not run (exit $($rb.Code))" }
    Remove-Item -LiteralPath (Join-Path $pushDir 'lock') -Force -ErrorAction SilentlyContinue
    if (-not (Test-Free)) { $p += 'lock not free' }
    Add-Result 'own-gate' $p ''

    # 18. exclusive-gpu-busy: waiting for a busy gpu, -Gpu -Exclusive leaves the build slots alone
    $p = @()
    $env:GRID_BUILD_LOCK_TEST_NOW = $dayClock
    $order = Join-Path $Root 'order-gpubusy.txt'; $mark = Join-Path $Root 'gpubusy.held'; $go = Join-Path $Root 'gpubusy.go'
    # Keeps the gpu until the ordinary build has run (or 60 s).
    $w = Start-Wrapper @('-Gpu', '-HoldMinutes', '2', $ps, '-NoProfile', '-Command', "Set-Content -LiteralPath '$mark' -Value x; for (`$i = 0; `$i -lt 240 -and -not (Test-Path -LiteralPath '$go'); `$i++) { Start-Sleep -Milliseconds 250 }; Add-Content -LiteralPath '$order' -Value gpu")
    for ($i = 0; $i -lt 240 -and -not (Test-Path -LiteralPath $mark); $i++) { Start-Sleep -Milliseconds 250 }
    if (-not (Test-Path -LiteralPath $mark)) { $p += 'the gpu holder never ran' }
    $probe = "try { [IO.File]::Open('$(Join-Path $Root 'lock')', 'Open', 'ReadWrite', 'Read').Close(); Write-Output 'lock1 free' } catch { Write-Output 'lock1 busy' }; Add-Content -LiteralPath '$order' -Value exclusive"
    $x = Start-Wrapper @('-Gpu', '-Exclusive', '-HoldMinutes', '1', $ps, '-NoProfile', '-Command', $probe)
    $waits = $false
    for ($i = 0; $i -lt 240 -and -not $waits; $i++) { Start-Sleep -Milliseconds 250; $waits = (@(Get-Content -LiteralPath $x.Out -ErrorAction SilentlyContinue) -join "`n") -match 'build slots stay free meanwhile' }
    if (-not $waits) { $p += 'exclusive did not report that it waits for the gpu' }
    $ry = Invoke-Wrapper @('-HoldMinutes', '1', $ps, '-NoProfile', '-Command', "Add-Content -LiteralPath '$order' -Value ordinary")
    Set-Content -LiteralPath $go -Value x
    $rw = Wait-Wrapper $w; $rx = Wait-Wrapper $x
    if ($rw.Code -ne 0 -or $rx.Code -ne 0 -or $ry.Code -ne 0) { $p += "exit $($rw.Code)/$($rx.Code)/$($ry.Code)" }
    $got = @(Get-Content -LiteralPath $order -ErrorAction SilentlyContinue) -join ','
    if ($got -ne 'ordinary,gpu,exclusive') { $p += "order $got" }
    if ($rx.Out -notmatch 'lock1 busy') { $p += 'exclusive ran without the build slot' }
    $taken = @(foreach ($f in 'history.jsonl', 'gpu\history.jsonl') {
        Get-Content -LiteralPath (Join-Path $Root $f) -ErrorAction SilentlyContinue | ForEach-Object { try { $_ | ConvertFrom-Json } catch {} } |
            Where-Object { $_.pid -eq $x.P.Id -and $_.event -eq 'acquired' } | ForEach-Object { [DateTime]::Parse("$($_.started_utc)").ToUniversalTime() } })
    if ($taken.Count -ne 2) { $p += "$($taken.Count) acquired events, expected 2" }
    elseif ([Math]::Abs(($taken[1] - $taken[0]).TotalSeconds) -gt 10) { $p += "build and gpu taken $([int]($taken[1] - $taken[0]).TotalSeconds) s apart" }
    if (-not (Test-Free)) { $p += 'lock not free' }
    Add-Result 'exclusive-gpu-busy' $p ''

    # 19. exclusive-old-client: a build holder that waits for the gpu passes the exclusive request
    $p = @()
    $mark = Join-Path $Root 'oldclient.held'; $order = "$mark.order"
    $h = Start-Process -FilePath $ps -WindowStyle Hidden -PassThru -ArgumentList @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "`"$(Join-Path $work 'holder.ps1')`"", "`"$lockScript`"", 'oldclient', $tag, "`"$mark`"")
    for ($i = 0; $i -lt 240 -and -not (Test-Path -LiteralPath $mark); $i++) { Start-Sleep -Milliseconds 250 }
    if (-not (Test-Path -LiteralPath $mark)) { $p += 'the old client never took the build lock' }
    $rx = Invoke-Wrapper @('-Gpu', '-Exclusive', '-HoldMinutes', '1', $ps, '-NoProfile', '-Command', "Add-Content -LiteralPath '$order' -Value exclusive")
    if (-not $h.WaitForExit(60000)) { $p += 'the old client did not finish'; Stop-Process -Id $h.Id -Force -ErrorAction SilentlyContinue }
    if ($rx.Code -ne 0) { $p += "exclusive exit $($rx.Code)" }
    $got = @(Get-Content -LiteralPath $order -ErrorAction SilentlyContinue) -join ','
    if ($got -ne 'old,exclusive') { $p += "order $got" }
    if ($rx.Out -notmatch 'lets a waiter pass') { $p += 'exclusive did not say that it lets the waiter pass' }
    if (-not (Test-Free)) { $p += 'lock not free' }
    Add-Result 'exclusive-old-client' $p ''

    # 20. gpu-yield: a push gate's reservation goes before a long gpu run, once; a short run passes
    $p = @()
    $order = Join-Path $Root 'yield.order'; $reserve = Join-Path $Root 'gpu\reserve'
    New-Item -ItemType Directory -Force -Path $reserve | Out-Null
    $me = [Diagnostics.Process]::GetCurrentProcess()
    function Set-Reservation([string]$Id, [int]$ProcId, [double]$Minutes) {
        $rec = [ordered]@{ id = $Id; pid = $ProcId; pid_start = $(if ($ProcId -eq $PID) { $me.StartTime.ToUniversalTime().ToString('o') } else { '2020-01-01T00:00:00.0000000Z' }); purpose = "test gate $Id"
            worktree = $Root; created_utc = (Get-Date).ToUniversalTime().ToString('o'); expires_utc = (Get-Date).AddMinutes($Minutes).ToUniversalTime().ToString('o') }
        [IO.File]::WriteAllText((Join-Path $reserve "$ProcId.json"), ($rec | ConvertTo-Json -Compress))
    }
    function Wait-Text([string]$File, [string]$Pattern) {
        for ($i = 0; $i -lt 160; $i++) { if ((@(Get-Content -LiteralPath $File -ErrorAction SilentlyContinue) -join "`n") -match $Pattern) { return $true }; Start-Sleep -Milliseconds 250 }
        return $false
    }
    function Gpu-Args([string]$Minutes, [string]$Word) { return @('-Gpu', '-HoldMinutes', $Minutes, $ps, '-NoProfile', '-Command', "Add-Content -LiteralPath '$order' -Value $Word") }
    Set-Reservation 'dead' 999999 30
    Set-Reservation 'expired' $PID -1
    $r0 = Invoke-Wrapper (Gpu-Args '12' 'free')
    if ($r0.Out -match 'push gate') { $p += 'a dead or expired reservation held a long run back' }
    Set-Reservation 'one' $PID 30
    $long = Start-Wrapper (Gpu-Args '12' 'long')
    if (-not (Wait-Text $long.Out 'lets the push gate')) { $p += 'the long run did not say that it yields' }
    if ((Get-Status) -notmatch 'gpu_lock: reserved by the push gate') { $p += '-Status does not show the reservation' }
    $r1 = Invoke-Wrapper (Gpu-Args '2' 'short')
    # The gate itself has priority and passes too; then a second gate must not hold the run again.
    $r2 = Invoke-Wrapper (@('-Priority') + (Gpu-Args '30' 'gate'))
    Set-Reservation 'two' $PID 30
    $r3 = Wait-Wrapper $long 60
    if ($r0.Code -ne 0 -or $r1.Code -ne 0 -or $r2.Code -ne 0 -or $r3.Code -ne 0) { $p += "exit $($r0.Code)/$($r1.Code)/$($r2.Code)/$($r3.Code)" }
    $got = @(Get-Content -LiteralPath $order -ErrorAction SilentlyContinue) -join ','
    if ($got -ne 'free,short,gate,long') { $p += "order $got" }
    Remove-Item -LiteralPath (Join-Path $reserve "$PID.json") -Force -ErrorAction SilentlyContinue
    Add-Result 'gpu-yield' $p ''

    # 22. exclusive-drain: while an exclusive run waits for a build to end, short gpu runs pass it
    $p = @()
    $env:GRID_BUILD_LOCK_TEST_NOW = $dayClock
    $order = Join-Path $Root 'drain.order'; $mark = Join-Path $Root 'drain.held'; $go = Join-Path $Root 'drain.go'
    $b = Start-Wrapper @('-HoldMinutes', '4', $ps, '-NoProfile', '-Command', "Set-Content -LiteralPath '$mark' -Value x; for (`$i = 0; `$i -lt 720 -and -not (Test-Path -LiteralPath '$go'); `$i++) { Start-Sleep -Milliseconds 250 }; Add-Content -LiteralPath '$order' -Value build")
    for ($i = 0; $i -lt 240 -and -not (Test-Path -LiteralPath $mark); $i++) { Start-Sleep -Milliseconds 250 }
    if (-not (Test-Path -LiteralPath $mark)) { $p += 'the build holder never ran' }
    $x = Start-Wrapper (@('-Gpu', '-Exclusive') + (Gpu-Args '1' 'exclusive')[1..9])
    if (-not (Wait-Text $x.Out 'build_lock: waiting for')) { $p += 'exclusive did not wait for the build slots' }
    $long = Start-Wrapper (Gpu-Args '12' 'long')
    if (-not (Wait-Text $long.Out 'gpu_lock: waiting for')) { $p += 'the long run did not wait' }
    $r1 = Invoke-Wrapper (Gpu-Args '2' 'short')
    Set-Content -LiteralPath $go -Value x
    $r2 = Wait-Wrapper $b 60; $r3 = Wait-Wrapper $x 90; $r4 = Wait-Wrapper $long 60
    if ($r1.Code -ne 0 -or $r2.Code -ne 0 -or $r3.Code -ne 0 -or $r4.Code -ne 0) { $p += "exit $($r1.Code)/$($r2.Code)/$($r3.Code)/$($r4.Code)" }
    $got = @(Get-Content -LiteralPath $order -ErrorAction SilentlyContinue) -join ','
    if ($got -ne 'short,build,exclusive,long') { $p += "order $got" }
    if (-not (Test-Free)) { $p += 'lock not free' }
    Add-Result 'exclusive-drain' $p ''

    # 21. quiet: one build slot at night, no long or exclusive gpu run, short ones pass, off frees
    $p = @()
    $env:GRID_BUILD_LOCK_TEST_NOW = $nightClock
    Remove-Item -LiteralPath $order -Force -ErrorAction SilentlyContinue
    $on = Invoke-Wrapper @('-Quiet', 'on', '-Hours', '2')
    if ($on.Code -ne 0 -or $on.Out -notmatch 'quiet mode on until 2026-12-11 05:00') { $p += "on: $($on.Code) $($on.Out)" }
    if ((Get-Status) -notmatch 'mode quiet') { $p += '-Status does not show the mode' }
    $long = Start-Wrapper (Gpu-Args '12' 'long')
    $ex = Start-Wrapper (@('-Gpu', '-Exclusive') + (Gpu-Args '2' 'exclusive' | Select-Object -Skip 1))
    if (-not (Wait-Text $long.Out 'quiet mode is on')) { $p += 'the long run does not name quiet mode' }
    if (-not (Wait-Text $ex.Out 'quiet mode is on')) { $p += 'the exclusive run does not name quiet mode' }
    $r1 = Invoke-Wrapper (Gpu-Args '2' 'short')
    if ($r1.Out -notmatch 'limit 6 min') { $p += "the hold limit is not three times as long: $($r1.Out)" }
    $off = Invoke-Wrapper @('-Quiet', 'off')
    if ($off.Out -notmatch 'mode night-auto, 2 slot') { $p += "off: $($off.Out)" }
    $r2 = Wait-Wrapper $long 60; $r3 = Wait-Wrapper $ex 60
    if ($r1.Code -ne 0 -or $r2.Code -ne 0 -or $r3.Code -ne 0) { $p += "exit $($r1.Code)/$($r2.Code)/$($r3.Code)" }
    $got = @(Get-Content -LiteralPath $order -ErrorAction SilentlyContinue)
    if ($got.Count -ne 3 -or $got[0] -ne 'short') { $p += "order $($got -join ',')" }
    $null = Invoke-Wrapper @('-Quiet', 'on', '-Hours', '2')
    $env:GRID_BUILD_LOCK_TEST_NOW = '2026-12-11T05:01:00'
    if ((Get-Status) -match 'mode quiet') { $p += 'quiet mode did not expire' }
    $r = Invoke-Wrapper @('-Quiet', 'maybe')
    if ($r.Code -eq 0 -or $r.Out -notmatch 'usage: build_lock.ps1 -Quiet') { $p += "a wrong argument was accepted (exit $($r.Code))" }
    $env:GRID_BUILD_LOCK_TEST_NOW = $dayClock
    if (-not (Test-Free)) { $p += 'lock not free' }
    Add-Result 'quiet' $p ''
    }
} finally {
    # Only processes this test started (tagged), and only the watchdogs of its own root.
    foreach ($x in @(Get-Tagged) + @(Get-TestWatchdogs)) { Stop-Process -Id $x.ProcessId -Force -ErrorAction SilentlyContinue }
}

$failed = @($results | Where-Object { -not $_.Ok })
$parts = @($results | ForEach-Object { if ($_.Ok) { "$($_.Name) ok$(if ($_.Note) { " ($($_.Note))" })" } else { "$($_.Name) FAIL ($($_.Problems -join '; '))" } })
$verdict = if ($failed.Count) { 'FAIL' } else { 'PASS' }
"build_lock_test: $verdict $($results.Count - $failed.Count)/$($results.Count): $($parts -join ', '); root $Root" | Tee-Object -FilePath (Join-Path $Root 'verdict.txt')
exit $(if ($failed.Count) { 1 } else { 0 })
