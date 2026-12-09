<#
.SYNOPSIS
Keep C:\cargo-build under a size cap (default 150 GiB) for all agents: when it is over, evict orphans, then debug profile dirs, then least recently used build dirs, down to 80 % of the cap.

.DESCRIPTION
Every checkout builds into its own C:/cargo-build/{2 hex}/{14 hex} (F328). prune_build_dirs.ps1
removes only orphans; build dirs of checkouts that still exist (Codex's staging checkouts,
idle worktrees) were never removed and on 7 December 2026 filled 230 GB. This script caps the
total (docs/DISK_USAGE.md section 9).

1. It measures every folder under -Root (fast: compiled enumeration, no du over C:). When the
   total is at or under -LimitGB it stops: the common case costs only the measurement.
2. Over the limit, it evicts until the total is at or under -TargetRatio x -LimitGB
   (hysteresis, default 80 %), in this order, each step least recently used first (newest file):
   a. orphans: build dirs that no live checkout reports (as prune_build_dirs.ps1);
   b. `debug` profile dirs inside live build dirs (we build release only; cargo rebuilds a
      missing profile dir);
   c. whole live build dirs. The checkout keeps its sources; its next cargo command rebuilds,
      or `tools\seed_build_dir.ps1` refills the empty build dir in seconds.
3. It never touches:
   - `seed`, `cap-build-dirs`, the lock folders and every other folder whose name is not
     {2 hex}\{14 hex};
   - a dir with a file changed within -MinIdleHours (default 2 h);
   - the build dir of the current holder of the build, gpu or push lock and of every live
     waiter in their queues (tools\build_lock.ps1);
   - a build dir from which a process is running;
   - any tree that contains a junction, symlink or other reparse point (`refuse`).
   Deletes go through build_dir_lib.ps1 (Remove-BuildTree): only real directories directly
   under the validated root, measured without links right before.

Dry run by default; -Apply deletes. Every run writes its output to
C:\cargo-build\cap-build-dirs\last-run.txt and one line to cap.log there; only one run at a time
(run.lock). An -Apply run also touches the `stamp` file there.

    powershell -NoProfile -File tools\cap_build_dirs.ps1                 # dry run
    powershell -NoProfile -File tools\cap_build_dirs.ps1 -Apply
    powershell -NoProfile -File tools\cap_build_dirs.ps1 -SelfTest       # synthetic root in %TEMP%
    powershell -NoProfile -File tools\cap_build_dirs.ps1 -RegisterTask   # hourly task, current user

Triggers: tools\build_lock.ps1 starts `-Apply -Quiet` detached on a lock acquisition when the
stamp is older than 30 min (no delay for the build), and the Windows scheduled task
"DRIG cap build dirs" runs it hourly under the current user (catches cargo runs outside the lock).

.PARAMETER LimitGB
Cap in GiB (1024^3 bytes). Default 150.

.PARAMETER TargetRatio
Evict down to this share of the cap. Default 0.8.

.PARAMETER MinIdleHours
Never evict a dir with a file younger than this. Default 2.

.PARAMETER Quiet
Print only the verdict line (the full output still goes to last-run.txt).

.PARAMETER RegisterTask
Register (or replace) the hourly scheduled task for this script's path and exit.
#>
param(
    [string]$Root = 'C:\cargo-build',
    [double]$LimitGB = 150,
    [double]$TargetRatio = 0.8,
    [double]$MinIdleHours = 2,
    [switch]$Apply,
    [switch]$Quiet,
    [switch]$SelfTest,
    [switch]$RegisterTask,
    [string]$TaskName = 'DRIG cap build dirs'
)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'build_dir_lib.ps1')
# Lock records (Read-BuildLockFile, Test-BuildLockRecordDead, Get-BuildLockRoot); its wrapper
# part does not run when dot-sourced.
. (Join-Path $PSScriptRoot 'build_lock.ps1')

$script:CapLines = New-Object System.Collections.Generic.List[string]
# Lines go to the host, not the pipeline, so functions that print still return clean values.
function Say([string]$Line) {
    $script:CapLines.Add($Line)
    if (-not $Quiet) { Write-Host $Line }
}
function Format-GiB([long]$Bytes) { return ('{0:N1} GiB' -f ($Bytes / 1GB)) }

# Build dirs that must stay: lock holders and queue waiters (build, gpu, push), and dirs a
# running process was started from. Returns lower-case build dir -> reason.
function Get-ProtectedBuildDirs([string]$Root, [hashtable]$Live) {
    $protected = @{}
    $byTree = @{}
    foreach ($k in $Live.Keys) { $byTree[$Live[$k].ToLower().TrimEnd('\')] = $k }
    $resolve = {
        param([string]$Tree)
        if (-not $Tree) { return $null }
        $t = $Tree.ToLower().TrimEnd('\')
        # The record's worktree is the holder's current directory: the checkout or a folder in it.
        $best = $null
        foreach ($w in $byTree.Keys) { if (($t -eq $w -or $t.StartsWith("$w\")) -and (-not $best -or $w.Length -gt $best.Length)) { $best = $w } }
        if ($best) { return $byTree[$best] }
        for ($d = $Tree; $d; $d = Split-Path -Parent $d) {
            $b = Get-BuildDir $d
            if ($b) { return $b.ToLower() }
        }
        return $null
    }
    foreach ($kind in @('build', 'gpu', 'push')) {
        $lockRoot = Get-BuildLockRoot $kind
        $records = @()
        # Every held slot (lock, lock.2, lock.3 of the build lock at night).
        $slotFiles = @(Join-Path $lockRoot 'lock')
        if ($kind -eq 'build') { $slotFiles += @((Join-Path $lockRoot 'lock.2'), (Join-Path $lockRoot 'lock.3')) }
        foreach ($sf in $slotFiles) {
            $holder = Read-BuildLockFile $sf
            if ($holder) { $records += , @('holder', $holder) }
        }
        foreach ($f in @(Get-ChildItem -LiteralPath (Join-Path $lockRoot 'queue') -Filter '*.json' -ErrorAction SilentlyContinue)) {
            $r = Read-BuildLockFile $f.FullName
            if ($r) { $records += , @('waiter', $r) }
        }
        foreach ($pair in $records) {
            $rec = $pair[1]
            if (Test-BuildLockRecordDead $rec) { continue }
            $b = & $resolve $rec.worktree
            if ($b) { $protected[$b] = "$kind-lock $($pair[0]) pid $($rec.pid) [$($rec.purpose)]" }
        }
    }
    $rootFull = [IO.Path]::GetFullPath($Root).TrimEnd('\').ToLower()
    foreach ($p in @(Get-CimInstance Win32_Process -Property ProcessId, Name, ExecutablePath -ErrorAction SilentlyContinue)) {
        $exe = "$($p.ExecutablePath)".ToLower()
        if (-not $exe.StartsWith("$rootFull\")) { continue }
        $parts = $exe.Substring($rootFull.Length + 1).Split('\')
        if ($parts.Count -ge 3 -and $parts[0] -match '^[0-9a-f]{2}$' -and $parts[1] -match '^[0-9a-f]{14}$') {
            $protected["$rootFull\$($parts[0])\$($parts[1])"] = "running $($p.Name) pid $($p.ProcessId)"
        }
    }
    return $protected
}

<#
The cap itself, on a given root. -GetLive returns the live map (lower-case build dir -> checkout),
-GetProtected (with the live map) the protected dirs; both run only when the root is over the
limit. Returns a summary object; the lines go through Say.
#>
function Invoke-BuildDirCap {
    param(
        [string]$Root, [long]$LimitBytes, [long]$TargetBytes, [double]$MinIdleHours,
        [scriptblock]$GetLive, [scriptblock]$GetProtected, [switch]$Apply, [datetime]$Now = (Get-Date)
    )
    $began = Get-Date
    $rootItem = Get-Item -LiteralPath $Root -Force
    if ($rootItem.Attributes.HasFlag([IO.FileAttributes]::ReparsePoint)) { throw "build root $Root is a link; refusing" }
    $named = [long]0
    $dirs = New-Object System.Collections.Generic.List[object]
    foreach ($p in @(Get-ChildItem -LiteralPath $Root -Directory -Force)) {
        $isBucket = $p.Name -match '^[0-9a-f]{2}$' -and -not $p.Attributes.HasFlag([IO.FileAttributes]::ReparsePoint)
        if (-not $isBucket) {
            if (-not $p.Attributes.HasFlag([IO.FileAttributes]::ReparsePoint)) {
                try { $named += (Measure-Dir $p.FullName -SkipLinks).Bytes } catch { Say "note    $($p.FullName) not measured: $_" }
            }
            continue
        }
        foreach ($h in @(Get-ChildItem -LiteralPath $p.FullName -Directory -Force)) {
            $d = [pscustomobject]@{ Path = $h.FullName; Key = $h.FullName.ToLower(); Bytes = [long]0; Newest = [datetime]::MinValue; Refuse = $null; Live = $null }
            if ($h.Name -notmatch '^[0-9a-f]{14}$' -or $h.Attributes.HasFlag([IO.FileAttributes]::ReparsePoint)) {
                $d.Refuse = 'not a plain {14 hex} build dir'
            }
            if (-not $d.Refuse) {
                try { $m = Measure-Dir $h.FullName; $d.Bytes = $m.Bytes; $d.Newest = $m.Newest }
                catch { $d.Refuse = "$_" }
            }
            if ($d.Refuse -and -not $h.Attributes.HasFlag([IO.FileAttributes]::ReparsePoint)) {
                try { $m = Measure-Dir $h.FullName -SkipLinks; $d.Bytes = $m.Bytes; $d.Newest = $m.Newest } catch {}
            }
            $dirs.Add($d)
        }
    }
    $total = $named
    foreach ($d in $dirs) { $total += $d.Bytes }
    $start = $total
    $measureS = [int]((Get-Date) - $began).TotalSeconds
    Say ("total   {0} in {1} build dirs + {2} in named folders; limit {3}, target {4} (measured in {5} s)" -f
        (Format-GiB $total), $dirs.Count, (Format-GiB $named), (Format-GiB $LimitBytes), (Format-GiB $TargetBytes), $measureS)
    $summary = [pscustomobject]@{ Start = $start; End = $total; Freed = [long]0; Evicted = 0; Orphans = 0; Debug = 0; Lru = 0; Over = $false; Seconds = 0 }
    if ($total -le $LimitBytes) {
        $summary.Seconds = [int]((Get-Date) - $began).TotalSeconds
        return $summary
    }
    $summary.Over = $true
    $live = & $GetLive
    $protected = & $GetProtected $live
    foreach ($d in $dirs) { if ($live.ContainsKey($d.Key)) { $d.Live = $live[$d.Key] } }
    foreach ($k in $protected.Keys) { Say "protect $k  $($protected[$k])" }
    $cutoff = $Now.AddHours(-$MinIdleHours)
    $verb = if ($Apply) { 'evicted' } else { 'would evict' }

    # One candidate: checks, delete, bookkeeping. $Owner is the build dir it belongs to.
    $consider = {
        param($Tag, $Path, [long]$Bytes, [datetime]$Newest, $Owner, $Refuse)
        if ($total -le $TargetBytes) { return $false }
        if ($Refuse) { Say "refuse  $Path  $Refuse"; return $false }
        if ($protected.ContainsKey($Owner.Key)) { Say "keep    $Path  $($protected[$Owner.Key])"; return $false }
        if ($Newest -gt $cutoff) { Say ("keep    {0}  changed {1:MM-dd HH:mm}, within {2} h" -f $Path, $Newest, $MinIdleHours); return $false }
        if ($Apply) {
            try { Remove-BuildTree $Root $Path } catch { Say "refuse  $Path  $_"; return $false }
        }
        $script:capTotal = $total - $Bytes
        Say ("{0} {1} {2,9}  last change {3:yyyy-MM-dd HH:mm}{4}" -f $Tag, $Path, (Format-GiB $Bytes), $Newest, $(if ($Owner.Live) { "  ($($Owner.Live))" } else { '' }))
        return $true
    }
    # a. orphans
    foreach ($d in @($dirs | Where-Object { -not $_.Live } | Sort-Object Newest)) {
        if ($total -le $TargetBytes) { break }
        if (& $consider 'orphan ' $d.Path $d.Bytes $d.Newest $d $d.Refuse) {
            $total = $script:capTotal; $summary.Orphans++
        }
    }
    # b. debug profile dirs of live build dirs
    if ($total -gt $TargetBytes) {
        $debugs = New-Object System.Collections.Generic.List[object]
        foreach ($d in @($dirs | Where-Object { $_.Live -and -not $_.Refuse })) {
            $cands = @(Join-Path $d.Path 'debug')
            foreach ($t in @(Get-ChildItem -LiteralPath $d.Path -Directory -Force -ErrorAction SilentlyContinue)) {
                if ($t.Name -match '^[a-z0-9_]+(-[a-z0-9_.]+){2,4}$') { $cands += (Join-Path $t.FullName 'debug') }
            }
            foreach ($c in $cands) {
                if (-not (Test-Path -LiteralPath $c -PathType Container)) { continue }
                $x = [pscustomobject]@{ Path = $c; Bytes = [long]0; Newest = [datetime]::MinValue; Refuse = $null; Owner = $d }
                try { $m = Measure-Dir $c; $x.Bytes = $m.Bytes; $x.Newest = $m.Newest } catch { $x.Refuse = "$_" }
                $debugs.Add($x)
            }
        }
        foreach ($x in @($debugs | Sort-Object Newest)) {
            if ($total -le $TargetBytes) { break }
            if (& $consider 'debug  ' $x.Path $x.Bytes $x.Newest $x.Owner $x.Refuse) {
                $total = $script:capTotal; $summary.Debug++; $x.Owner.Bytes -= $x.Bytes
            }
        }
    }
    # c. whole live build dirs, least recently used first
    foreach ($d in @($dirs | Where-Object { $_.Live } | Sort-Object Newest)) {
        if ($total -le $TargetBytes) { break }
        if (& $consider 'lru    ' $d.Path $d.Bytes $d.Newest $d $d.Refuse) {
            $total = $script:capTotal; $summary.Lru++
        }
    }
    if ($Apply) {
        foreach ($p in @(Get-ChildItem -LiteralPath $Root -Directory -Force | Where-Object { $_.Name -match '^[0-9a-f]{2}$' -and -not $_.Attributes.HasFlag([IO.FileAttributes]::ReparsePoint) })) {
            if (-not (Get-ChildItem -LiteralPath $p.FullName -Force | Select-Object -First 1)) { Remove-Item -LiteralPath $p.FullName -Force }
        }
    }
    $summary.End = $total
    $summary.Freed = $start - $total
    $summary.Evicted = $summary.Orphans + $summary.Debug + $summary.Lru
    $summary.Seconds = [int]((Get-Date) - $began).TotalSeconds
    if ($total -gt $TargetBytes) { Say "note    still over the target: nothing else may be evicted (recent, protected or refused)" }
    return $summary
}

function Format-CapVerdict($S, [long]$LimitBytes, [bool]$Applied) {
    if (-not $S.Over) { return ("cap_build_dirs: OK {0} <= limit {1}, nothing to do ({2} s)" -f (Format-GiB $S.Start), (Format-GiB $LimitBytes), $S.Seconds) }
    $verb = if ($Applied) { 'freed' } else { 'would free (dry run, pass -Apply)' }
    return ("cap_build_dirs: OVER {0} > limit {1}; {2} {3} in {4} dirs (orphans {5}, debug {6}, lru {7}) -> {8} ({9} s)" -f
        (Format-GiB $S.Start), (Format-GiB $LimitBytes), $verb, (Format-GiB $S.Freed), $S.Evicted, $S.Orphans, $S.Debug, $S.Lru, (Format-GiB $S.End), $S.Seconds)
}

# ---- self-test: a synthetic root in %TEMP%, never C:\cargo-build ---------------------------
function Invoke-CapSelfTest {
    $base = Join-Path ([IO.Path]::GetTempPath()) ("cap-build-dirs-test-" + [guid]::NewGuid().ToString('N').Substring(0, 8))
    $root = Join-Path $base 'root'
    $outside = Join-Path $base 'outside'
    $fails = New-Object System.Collections.Generic.List[string]
    $old = (Get-Date).AddDays(-3)
    function New-Fixture([string]$Dir, [int]$MiB, [datetime]$When) {
        New-Item -ItemType Directory -Force -Path $Dir | Out-Null
        $f = Join-Path $Dir 'blob.bin'
        $fs = [IO.File]::Create($f); $fs.SetLength([long]$MiB * 1MB); $fs.Close()
        [IO.File]::SetLastWriteTime($f, $When)
    }
    try {
        # name -> (MiB, age)                          role
        New-Fixture "$root\aa\00000000000001\release" 4 $old.AddHours(-5)    # orphan, oldest
        New-Fixture "$root\aa\00000000000002\release" 3 $old                 # live; its debug dir:
        New-Fixture "$root\aa\00000000000002\debug" 6 $old.AddHours(-1)
        New-Fixture "$root\bb\00000000000003\release" 8 (Get-Date)            # live, changed now
        New-Fixture "$root\bb\00000000000004\release" 5 $old.AddHours(-9)    # orphan with a junction
        New-Fixture "$root\cc\00000000000005\release" 7 $old.AddHours(-8)    # live, lock holder
        New-Fixture "$root\dd\00000000000006\release" 9 $old.AddHours(-7)    # live, oldest live
        New-Fixture "$root\dd\00000000000007\release" 9 $old.AddHours(-6)    # live, next
        New-Fixture "$root\ee\00000000000008\release" 1 $old.AddHours(-20)   # orphan, but one
        New-Fixture "$root\ee\00000000000008\incremental" 1 (Get-Date).AddMinutes(-30) # file is recent
        New-Fixture "$root\seed\release" 20 $old.AddDays(-10)                # named
        New-Fixture "$outside\keep" 1 $old
        cmd /c "mklink /J `"$root\bb\00000000000004\link`" `"$outside`"" | Out-Null
        if (-not (Test-Path "$root\bb\00000000000004\link\keep\blob.bin")) { throw 'could not create the junction fixture' }
        $fixLive = @{}
        foreach ($n in @('aa\00000000000002', 'bb\00000000000003', 'cc\00000000000005', 'dd\00000000000006', 'dd\00000000000007')) {
            $fixLive["$root\$n".ToLower()] = "C:\fake\wt-$($n.Substring(3))"
        }
        $fixProt = @{ "$root\cc\00000000000005".ToLower() = 'build-lock holder pid 1 [test]' }
        # total 4+3+6+8+5+7+9+9+2+20 = 73 MiB; limit 60 MiB, target 48 MiB.
        $Quiet = $true   # Say looks it up through the callers
        $script:CapLines.Clear()
        $s = Invoke-BuildDirCap -Root $root -LimitBytes (60MB) -TargetBytes (48MB) -MinIdleHours 2 -GetLive { $fixLive } -GetProtected { param($l) $fixProt } -Apply
        $lines = @($script:CapLines)
        $gone = @(foreach ($n in @('aa\00000000000001', 'aa\00000000000002\debug', 'dd\00000000000006', 'dd\00000000000007')) { if (Test-Path "$root\$n") { $n } })
        if ($gone.Count) { $fails.Add("not evicted: $($gone -join ', ')") }
        foreach ($n in @('aa\00000000000002\release', 'bb\00000000000003', 'bb\00000000000004', 'cc\00000000000005', 'ee\00000000000008', 'seed')) {
            if (-not (Test-Path "$root\$n")) { $fails.Add("wrongly deleted: $n") }
        }
        if (-not (Test-Path "$outside\keep\blob.bin")) { $fails.Add('the junction target outside the root was touched') }
        if (-not ($lines | Where-Object { $_ -like 'refuse*00000000000004*' })) { $fails.Add('no refuse line for the junction dir') }
        if (-not ($lines | Where-Object { $_ -like 'keep*00000000000005*holder*' })) { $fails.Add('no keep line for the lock holder') }
        if (-not ($lines | Where-Object { $_ -like 'keep*00000000000008*within 2 h*' })) { $fails.Add('no keep line for the recent dir') }
        # Orphans oldest first: 04 refused (junction), 01 evicted: 69, 08 kept (recent). Debug of
        # 02: 63. LRU: 05 kept (holder), 06: 54, 07: 45 <= 48, stop, so 02 and 03 (newer) stay.
        if ($s.Orphans -ne 1 -or $s.Debug -ne 1 -or $s.Lru -ne 2 -or $s.End -ne 45MB) {
            $fails.Add("counts orphans=$($s.Orphans) debug=$($s.Debug) lru=$($s.Lru) end=$($s.End / 1MB) MiB, want 1/1/2/45")
        }
        # Under the limit: nothing happens.
        $script:CapLines.Clear()
        $s2 = Invoke-BuildDirCap -Root $root -LimitBytes (60MB) -TargetBytes (48MB) -MinIdleHours 2 -GetLive { throw 'live map read under the limit' } -GetProtected { throw 'x' } -Apply
        if ($s2.Over -or $s2.Evicted) { $fails.Add('a run under the limit evicted something') }
        # A path outside the allowed shapes is refused by the delete itself.
        foreach ($bad in @("$root\seed", "$root\aa", $outside, "$root\bb\00000000000004\link")) {
            if (-not (Test-BuildTreeTarget $root $bad)) { $fails.Add("Test-BuildTreeTarget accepted $bad") }
        }
        if (Test-BuildTreeTarget $root "$root\aa\00000000000002") { $fails.Add('Test-BuildTreeTarget refused a plain build dir') }
    } catch { $fails.Add("error: $_") }
    finally {
        if (Test-Path "$root\bb\00000000000004\link") { cmd /c "rmdir `"$root\bb\00000000000004\link`"" | Out-Null }
        if (Test-Path "$outside\keep\blob.bin") { cmd /c "rd /s /q `"$base`"" | Out-Null }
    }
    if ($fails.Count) {
        Write-Output "cap_build_dirs self-test: FAIL ($($fails.Count))"
        $fails | ForEach-Object { Write-Output "  - $_" }
        Write-Output '  run lines:'; $lines | ForEach-Object { Write-Output "    $_" }
        exit 1
    }
    Write-Output 'cap_build_dirs self-test: PASS (orphan, debug and LRU order; hysteresis target; recent, lock holder, named and junction dirs kept; under-limit run idle)'
    exit 0
}

function Register-CapTask {
    $ps = Join-Path $env:SystemRoot 'System32\WindowsPowerShell\v1.0\powershell.exe'
    # The main checkout, not this copy: a worktree goes away when its session is archived.
    $main = Split-Path -Parent (git -C $PSScriptRoot rev-parse --path-format=absolute --git-common-dir).Trim()
    $me = Join-Path $main 'tools\cap_build_dirs.ps1'
    if (-not (Test-Path -LiteralPath $me)) {
        Write-Output "cap_build_dirs: WARNING $me does not exist yet; the task fails until the main checkout has this script"
    }
    # conhost --headless: no console window flashes up every hour for the owner at the PC.
    $action = New-ScheduledTaskAction -Execute (Join-Path $env:SystemRoot 'System32\conhost.exe') `
        -Argument "--headless `"$ps`" -NoProfile -ExecutionPolicy Bypass -File `"$me`" -Apply -Quiet"
    $trigger = New-ScheduledTaskTrigger -Once -At ((Get-Date).AddMinutes(5)) -RepetitionInterval (New-TimeSpan -Hours 1)
    $principal = New-ScheduledTaskPrincipal -UserId "$env:USERDOMAIN\$env:USERNAME" -LogonType Interactive -RunLevel Limited
    $settings = New-ScheduledTaskSettingsSet -StartWhenAvailable -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries `
        -ExecutionTimeLimit (New-TimeSpan -Minutes 30) -MultipleInstances IgnoreNew
    Register-ScheduledTask -TaskName $TaskName -Action $action -Trigger $trigger -Principal $principal -Settings $settings `
        -Description 'DRIG: keep C:\cargo-build under its cap (tools\cap_build_dirs.ps1, docs/DISK_USAGE.md section 9).' -Force | Out-Null
    $t = Get-ScheduledTask -TaskName $TaskName
    Write-Output "cap_build_dirs: scheduled task '$TaskName' registered ($($t.State)), hourly, user $($env:USERNAME): $me -Apply -Quiet"
}

# ---- main ------------------------------------------------------------------------------------
if ($SelfTest) { Invoke-CapSelfTest }
if ($RegisterTask) { Register-CapTask; exit 0 }

$limitBytes = [long]($LimitGB * 1GB)
$targetBytes = [long]($LimitGB * $TargetRatio * 1GB)
$stateDir = Join-Path $Root 'cap-build-dirs'
New-Item -ItemType Directory -Force -Path $stateDir | Out-Null
$runLock = $null
try { $runLock = [IO.File]::Open((Join-Path $stateDir 'run.lock'), 'OpenOrCreate', 'ReadWrite', 'None') }
catch { Write-Output 'cap_build_dirs: another run is active; nothing to do'; exit 0 }
try {
    if ($Apply) { [IO.File]::WriteAllText((Join-Path $stateDir 'stamp'), "$PID $((Get-Date).ToString('o'))") }
    $repo = Split-Path -Parent (git -C $PSScriptRoot rev-parse --path-format=absolute --git-common-dir).Trim()
    $s = Invoke-BuildDirCap -Root $Root -LimitBytes $limitBytes -TargetBytes $targetBytes -MinIdleHours $MinIdleHours -Apply:$Apply `
        -GetLive { Get-LiveBuildDirs $repo } -GetProtected { param($l) Get-ProtectedBuildDirs $Root $l }
    $verdict = Format-CapVerdict $s $limitBytes ([bool]$Apply)
    $script:CapLines.Add($verdict)
    Write-Output $verdict
    $mode = if ($Apply) { 'apply' } else { 'dry-run' }
    $head = "cap_build_dirs $mode $((Get-Date).ToString('yyyy-MM-dd HH:mm:ss')) pid $PID from $PSScriptRoot"
    [IO.File]::WriteAllLines((Join-Path $stateDir 'last-run.txt'), [string[]](@($head) + @($script:CapLines)))
    [IO.File]::AppendAllText((Join-Path $stateDir 'cap.log'), "$((Get-Date).ToString('yyyy-MM-dd HH:mm:ss')) $mode $verdict`r`n")
} catch {
    $msg = "cap_build_dirs: ERROR $_"
    try { [IO.File]::AppendAllText((Join-Path $stateDir 'cap.log'), "$((Get-Date).ToString('yyyy-MM-dd HH:mm:ss')) $msg`r`n") } catch {}
    Write-Output $msg
    exit 1
} finally { if ($runLock) { $runLock.Close() } }
exit 0
