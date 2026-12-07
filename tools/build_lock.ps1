<#
.SYNOPSIS
One cargo build at a time across every checkout on this PC (docs/TOOLCHAIN.md, "Build lock").

.DESCRIPTION
The PC is memory-bound (64 GiB, commit ~62 GiB under load): two release builds at once push
it into paging. Every script that builds takes this lock first, and so should ad-hoc cargo
commands of the sessions:

    powershell -NoProfile -File tools\build_lock.ps1 cargo build --release -p grid-app
    powershell -NoProfile -File tools\build_lock.ps1 -HoldMinutes 240 cargo run --release -p grid-tools --bin grid-soak -- long
    (Bash:  powershell.exe -NoProfile -File tools/build_lock.ps1 cargo clippy --release -p grid-app -- -D warnings)

Three locks, one per resource (F994 items 1 and 3):
- build (the default): compiling. cargo build, check, clippy, doc and `cargo test --no-run`.
- gpu (-Gpu): running what was built when the run uses the GPU or measures time: test runs,
  render smoke, captures, A/B and timing runs. It does not wait for compiles, so a measurement
  may overlap another session's build; the release line and the gpu holds.log (7th column) say
  for how many seconds. A timing run that needs a quiet machine adds -Exclusive: it takes the
  build lock first, then the gpu lock.
      powershell -NoProfile -File tools\build_lock.ps1 -Gpu -HoldMinutes 20 target\release\grid-app.exe ...
      powershell -NoProfile -File tools\build_lock.ps1 -Gpu -Exclusive -HoldMinutes 30 py -I tools\some_ab_run.py ...
- push (Enter-BuildLock -Kind push): push_main's rebase..push.
Lock order is push -> build -> gpu: a holder of a later lock that asks for an earlier one is
refused, so no two holders wait for each other. -Priority (push gates: prepush -Priority, which
push_main passes) queues before every ordinary waiter; a holder is never interrupted. Old
clients sort priority entries first too (their names are smaller).

The wrapper waits for its turn, runs the command, releases the lock and exits with the
command's exit code; when the command outlives the hold limit (-HoldMinutes, default
$BuildLockDefaultHoldMinutes min) it kills the command's whole process tree, appends a line to
timeouts.log and exits with 124. `cargo t` and `cargo td` work through it in worktrees too: it
expands the repository alias itself (Expand-CargoAlias, docs/TOOLCHAIN.md P9). Scripts
dot-source it instead:

    . (Join-Path $PSScriptRoot 'build_lock.ps1')
    $lock = Enter-BuildLock -Purpose 'update_prototype' -HoldMinutes 60
    try { ... cargo ... } finally { Exit-BuildLock $lock }

How it works (state lives in C:\cargo-build\build-lock, beside the build dirs; the environment
variable GRID_BUILD_LOCK_ROOT moves it, for tests such as tools\build_lock_test.ps1):
- `lock`: the holder keeps this file open with no write sharing. Windows closes the handle when
  the holder dies, so a crashed holder never leaves a stuck lock. Its content (JSON: pid,
  process start time, worktree, purpose, start time, hold limit, deadline, watchdog pid) is for
  the waiters and -Status to print; a leftover file from a dead pid is reported as stale and
  taken over.
- `queue\<ticks>-<pid>.json`: one entry per waiter, first come first served. Entries of dead
  pids (or of a pid reused by another process: start time differs) are deleted by whoever
  sees them. Waiters print their queue position and the holder when either changes, and
  every -ReportSeconds.
- Hold limit: every hold has one (-HoldMinutes, never unlimited). At acquisition the holder
  puts itself into a named Windows job object, so every process it starts, and their children
  even after their parent exits (cargo's test binaries), are members; and it starts a detached
  watchdog (this script with -Watchdog). The watchdog waits until the deadline plus a grace
  period (-GraceSeconds); if the same holder (pid, pid start, acquisition time) still holds the
  lock then, it kills the job's members, the holder's descendants and every process started
  after the acquisition from the checkout's target or build dir, appends a line to
  `timeouts.log` and so leaves the lock free. Cooperative holders (this wrapper, prepush.ps1
  through Invoke-BuildLockProcess) stop their own commands at the deadline and fail with a
  verdict before the watchdog acts. Exit-BuildLock stops the watchdog, kills leftover cargo test
  binaries of the job and appends the hold to `holds.log` (data for the limits).
- Every event of a hold (queued, acquired, released with exit code and outcome, left-queue,
  killed-at-limit, dead-holder-cleared) goes to `history.jsonl` in its lock root, one JSON
  object per line; tools\lock_board.py shows holders, queues and that history.
- Re-entrant: the holder sets GRID_BUILD_LOCK=<pid>; a child script that sees its ancestor
  still holding the lock (tools\release_playable.ps1 -> update_prototype.ps1) runs without
  queueing behind itself and under the ancestor's limit.
- Processes outside the lock are not stopped; the holder prints the cargo/rustc processes and
  the grid-app.exe, grid.exe, cargo test binaries and apitrace processes that run outside it
  (Get-BuildLockOutsideProcesses), so timing scripts can record a noisy measurement.

Inspect the locks and the queues:  powershell -NoProfile -File tools\build_lock.ps1 -Status
(gpu and push state live in C:\cargo-build\gpu-lock and push-lock; under GRID_BUILD_LOCK_ROOT
in its gpu and push subfolders.)
#>

$script:BuildLockRoot = if ($env:GRID_BUILD_LOCK_ROOT) { $env:GRID_BUILD_LOCK_ROOT } else { 'C:\cargo-build\build-lock' }
# Lock kinds, in lock order: a holder of a later kind never waits for an earlier one (push ->
# build -> gpu), so two holders cannot wait for each other. Each kind has its own root (lock,
# queue, holds.log); timeouts.log of every kind is the build root's. Under GRID_BUILD_LOCK_ROOT
# (tests) the gpu and push roots are its subfolders.
$script:BuildLockKinds = @('push', 'build', 'gpu')
$script:BuildLockRoots = @{
    build = $script:BuildLockRoot
    gpu = if ($env:GRID_GPU_LOCK_ROOT) { $env:GRID_GPU_LOCK_ROOT } elseif ($env:GRID_BUILD_LOCK_ROOT) { Join-Path $env:GRID_BUILD_LOCK_ROOT 'gpu' } else { 'C:\cargo-build\gpu-lock' }
    push = if ($env:GRID_PUSH_LOCK_ROOT) { $env:GRID_PUSH_LOCK_ROOT } elseif ($env:GRID_BUILD_LOCK_ROOT) { Join-Path $env:GRID_BUILD_LOCK_ROOT 'push' } else { 'C:\cargo-build\push-lock' }
}
$script:BuildLockEnvNames = @{ build = 'GRID_BUILD_LOCK'; gpu = 'GRID_GPU_LOCK'; push = 'GRID_PUSH_LOCK' }
# A priority entry (push gates, -Priority) is named by its ticks minus this: it sorts before every
# ordinary entry, for older copies of this script too (they sort the queue by name).
$script:BuildLockPriorityOffset = 100000000000000000
$script:BuildLockWatchdogPids = @()
$script:BuildLockScript = Join-Path $PSScriptRoot 'build_lock.ps1'
# Windows PowerShell 5.1 for the watchdog and .ps1 commands: under pwsh, $PSHOME has no powershell.exe.
$script:BuildLockPowerShell = Join-Path $env:SystemRoot 'System32\WindowsPowerShell\v1.0\powershell.exe'
# Default hold limits in minutes, about twice the longest successful run of each kind
# (measured 2026-11-23, docs/TOOLCHAIN.md "Build lock"): an ordinary cargo command 55 (an
# unseeded release build of grid-app 1607 s; the longest single cargo step of a passing gate
# 1258 s), Enter-BuildLock without -HoldMinutes the same.
$script:BuildLockDefaultHoldMinutes = 55
$script:BuildLockDefaultGraceSeconds = 120
$script:BuildLockJob = [IntPtr]::Zero
$script:BuildLockWatchdogPid = 0
$script:BuildLockDirs = $null

function Get-BuildLockProcessStart([int]$ProcessId) {
    try {
        $p = Get-Process -Id $ProcessId -ErrorAction Stop
        return $p.StartTime.ToUniversalTime().ToString('o')
    } catch { return $null }
}

# A record (lock content or queue entry) whose process is gone or was replaced.
function Test-BuildLockRecordDead($Record) {
    if (-not $Record -or -not $Record.pid) { return $true }
    $start = Get-BuildLockProcessStart ([int]$Record.pid)
    if (-not $start) { return $true }
    return ($Record.pid_start -and $start -ne $Record.pid_start)
}

# Parses a lock or queue record. PowerShell 7 (pwsh, which Codex runs scripts under) turns ISO
# date strings into DateTime values in ConvertFrom-Json; compared with a string or cast with
# [string] they become "12/02/2026 23:07:32", so every record looked dead (pid_start mismatch) and
# a pwsh waiter deleted every live queue entry, its own included, 52,794 times in five minutes on
# 3 December (log entry "Build lock queue under PowerShell 7"). The values go back to the round-trip strings
# that were written, so both hosts compare the same text.
function ConvertTo-BuildLockRecord($Object) {
    if ($Object) {
        foreach ($prop in @($Object.PSObject.Properties)) {
            if ($prop.Value -is [DateTime]) { $prop.Value = $prop.Value.ToUniversalTime().ToString('o') }
        }
    }
    return $Object
}
function ConvertFrom-BuildLockJson([string]$Text) { return (ConvertTo-BuildLockRecord ($Text | ConvertFrom-Json)) }

function Read-BuildLockFile([string]$Path) {
    try {
        $fs = [IO.File]::Open($Path, 'Open', 'Read', 'ReadWrite,Delete')
        try {
            $reader = New-Object IO.StreamReader($fs)
            $text = $reader.ReadToEnd()
        } finally { $fs.Close() }
        if (-not $text.Trim()) { return $null }
        return (ConvertFrom-BuildLockJson $text)
    } catch { return $null }
}

# Writes a queue entry. A waiter can find its entry gone while another process's delete of it is
# still pending (the file stays until every reader's handle closes; a new file of that name then
# fails with access denied, which killed career13's push_main on 2 December), so it retries for
# up to 5 s before it gives up.
function Write-BuildLockEntry([string]$Path, [string]$Json) {
    for ($try = 0; ; $try++) {
        try { [IO.File]::WriteAllText($Path, $Json); return }
        catch [IO.IOException], [UnauthorizedAccessException] { if ($try -ge 50) { throw }; Start-Sleep -Milliseconds 100 }
    }
}

function Format-BuildLockHolder($Holder) {
    if (-not $Holder) { return 'unknown holder (lock just taken)' }
    $since = ''
    try { $since = [int]((Get-Date).ToUniversalTime() - [DateTime]::Parse($Holder.started_utc).ToUniversalTime()).TotalMinutes } catch {}
    $limit = if ($Holder.hold_minutes) { " of $($Holder.hold_minutes) min limit" } else { ' (no limit recorded)' }
    return "pid $($Holder.pid) [$($Holder.purpose)] in $($Holder.worktree), $since min$limit"
}

function Get-BuildLockRoot([string]$Kind = 'build') {
    if (-not $script:BuildLockRoots.ContainsKey($Kind)) { throw "build_lock: unknown lock kind '$Kind' (push, build, gpu)" }
    if ($Kind -eq 'build') { return $script:BuildLockRoot }
    return $script:BuildLockRoots[$Kind]
}

function Get-BuildLockQueue([string]$Kind = 'build') {
    $dir = Join-Path (Get-BuildLockRoot $Kind) 'queue'
    if (-not (Test-Path -LiteralPath $dir)) { return @() }
    $live = @()
    foreach ($f in @(Get-ChildItem -LiteralPath $dir -Filter '*.json' -File | Sort-Object Name)) {
        $r = Read-BuildLockFile $f.FullName
        # The name is <ticks>-<pid>.json. This process's own entry is live by definition.
        $namePid = if ($f.BaseName -match '-(\d+)$') { [int]$Matches[1] } else { 0 }
        if ($namePid -eq $PID) { if ($r) { $live += [pscustomobject]@{ File = $f.FullName; Record = $r } }; continue }
        if (Test-BuildLockRecordDead $r) {
            # Unreadable entries younger than 10 s may still be being written; an older one is
            # removed only when the process named in the file name is gone (a live waiter's entry
            # can be unreadable for a moment while a delete or write of it is pending).
            $nameAlive = $namePid -and (Get-BuildLockProcessStart $namePid)
            if ($r -or ($f.LastWriteTime -lt (Get-Date).AddSeconds(-10) -and -not $nameAlive)) {
                Remove-Item -LiteralPath $f.FullName -Force -ErrorAction SilentlyContinue
                if ($r -and $r.pid) {
                    $ev = Get-BuildLockHistoryBase $r 'left-queue'
                    $ev.outcome = 'dead-in-queue'; $ev.wait_s = Get-BuildLockSecondsSince $r.queued_utc; $ev.cleared_by = $PID
                    Write-BuildLockHistory (Get-BuildLockRoot $Kind) $ev
                }
            }
            continue
        }
        $live += [pscustomobject]@{ File = $f.FullName; Record = $r }
    }
    return $live
}

# ---- processes ---------------------------------------------------------------------------------
function Get-BuildLockProcessTable {
    return @(Get-CimInstance Win32_Process -Property ProcessId, ParentProcessId, Name, ExecutablePath, CreationDate -ErrorAction SilentlyContinue)
}

# Pids of the live descendants of $RootPids (a child must not be older than its parent: pids are
# reused).
function Get-BuildLockDescendants([int[]]$RootPids, $Table) {
    $children = @{}; $created = @{}
    foreach ($p in $Table) {
        $id = [int]$p.ProcessId; $created[$id] = $p.CreationDate
        $pp = [int]$p.ParentProcessId
        if ($pp -eq $id) { continue }
        if (-not $children.ContainsKey($pp)) { $children[$pp] = New-Object System.Collections.Generic.List[int] }
        $children[$pp].Add($id)
    }
    $seen = @{}; $todo = New-Object System.Collections.Generic.Queue[int]
    foreach ($r in $RootPids) { if ($r) { $todo.Enqueue($r) } }
    while ($todo.Count) {
        $id = $todo.Dequeue()
        if (-not $children.ContainsKey($id)) { continue }
        foreach ($c in $children[$id]) {
            if ($seen.ContainsKey($c)) { continue }
            if ($created.ContainsKey($id) -and $created[$c] -and $created[$id] -and $created[$c] -lt $created[$id]) { continue }
            $seen[$c] = $true; $todo.Enqueue($c)
        }
    }
    return @($seen.Keys)
}

# Records the live descendants of $RootPids, and of the processes recorded before, as
# pid -> creation time: a grandchild whose parent exits stays known (the fallback when no job
# object is available).
function Update-BuildLockTracked([int[]]$RootPids, [hashtable]$Tracked) {
    $table = Get-BuildLockProcessTable
    $live = @{}; foreach ($p in $table) { $live[[int]$p.ProcessId] = $p }
    $roots = @($RootPids) + @($Tracked.Keys | Where-Object { $live.ContainsKey($_) -and $live[$_].CreationDate -eq $Tracked[$_] })
    foreach ($id in @(Get-BuildLockDescendants $roots $table)) {
        if (-not $Tracked.ContainsKey($id)) { $Tracked[$id] = $live[$id].CreationDate }
    }
}

function Initialize-BuildLockJobType {
    if ('GridBuildLockJob' -as [type]) { return $true }
    try {
        Add-Type -ErrorAction Stop -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class GridBuildLockJob {
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)] static extern IntPtr CreateJobObjectW(IntPtr attributes, string name);
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)] static extern IntPtr OpenJobObjectW(uint access, bool inherit, string name);
    [DllImport("kernel32.dll", SetLastError = true)] static extern bool AssignProcessToJobObject(IntPtr job, IntPtr process);
    [DllImport("kernel32.dll", SetLastError = true)] static extern bool TerminateJobObject(IntPtr job, uint code);
    [DllImport("kernel32.dll", SetLastError = true)] static extern bool QueryInformationJobObject(IntPtr job, int infoClass, IntPtr info, int length, IntPtr returned);
    [DllImport("kernel32.dll", SetLastError = true)] static extern IntPtr OpenProcess(uint access, bool inherit, int pid);
    [DllImport("kernel32.dll", SetLastError = true)] static extern bool CloseHandle(IntPtr handle);
    public static IntPtr Create(string name) { return CreateJobObjectW(IntPtr.Zero, name); }
    public static IntPtr Open(string name) { return OpenJobObjectW(0x1F001F, false, name); }
    public static bool Assign(IntPtr job, int pid) {
        IntPtr p = OpenProcess(0x0101, false, pid);
        if (p == IntPtr.Zero) return false;
        try { return AssignProcessToJobObject(job, p); } finally { CloseHandle(p); }
    }
    public static int[] Pids(IntPtr job) {
        int n = 16384, size = 8 + n * IntPtr.Size;
        IntPtr buf = Marshal.AllocHGlobal(size);
        try {
            if (!QueryInformationJobObject(job, 3, buf, size, IntPtr.Zero)) return new int[0];
            int count = Marshal.ReadInt32(buf, 4);
            int[] r = new int[count];
            for (int i = 0; i < count; i++) r[i] = (int)Marshal.ReadIntPtr(buf, 8 + i * IntPtr.Size).ToInt64();
            return r;
        } finally { Marshal.FreeHGlobal(buf); }
    }
    public static bool Terminate(IntPtr job, uint code) { return TerminateJobObject(job, code); }
    public static void Close(IntPtr handle) { CloseHandle(handle); }
}
'@
        return $true
    } catch { return $false }
}

function Get-BuildLockJobPids([IntPtr]$Job) {
    if ($Job -eq [IntPtr]::Zero) { return @() }
    return @([GridBuildLockJob]::Pids($Job))
}

# The checkout's target and build dirs (cargo metadata), for the "started from this checkout"
# rule; empty outside a cargo workspace.
function Get-BuildLockDirs([string]$Worktree = (Get-Location).Path) {
    if ($null -ne $script:BuildLockDirs) { return $script:BuildLockDirs }
    $dirs = @()
    $cargo = Get-Command cargo -ErrorAction SilentlyContinue
    if (-not $cargo -and (Test-Path "$env:USERPROFILE\.cargo\bin\cargo.exe")) { $cargo = Get-Command "$env:USERPROFILE\.cargo\bin\cargo.exe" }
    if ($cargo -and (Test-Path -LiteralPath (Join-Path $Worktree 'Cargo.toml'))) {
        $saved = $ErrorActionPreference; $ErrorActionPreference = 'Continue'
        try {
            Push-Location -LiteralPath $Worktree
            $json = & $cargo.Source metadata --format-version 1 --no-deps --offline 2>$null
            $m = ($json | Out-String | ConvertFrom-Json)
            foreach ($d in @($m.target_directory, $m.build_directory)) { if ($d) { $dirs += ([IO.Path]::GetFullPath($d).TrimEnd('\') + '\') } }
        } catch {} finally { Pop-Location; $ErrorActionPreference = $saved }
    }
    $script:BuildLockDirs = @($dirs | Sort-Object -Unique)
    return $script:BuildLockDirs
}

<#
Kills, twice over (a process may start another while the first pass runs): the members of $Job,
the live descendants of $RootPids, the live processes in $Tracked (same creation time) and the
processes started after $Since whose executable lies under one of $Dirs. Never $PID or $Except.
Returns the killed processes as "name(pid)" strings.
#>
function Stop-BuildLockProcesses {
    param([int[]]$RootPids = @(), [hashtable]$Tracked = @{}, [IntPtr]$Job = [IntPtr]::Zero, [string[]]$Dirs = @(), [datetime]$Since = [datetime]::MaxValue, [int[]]$Except = @())
    $killed = New-Object System.Collections.Generic.List[string]
    $skip = @{ $PID = $true }; foreach ($e in $Except) { $skip[$e] = $true }
    for ($pass = 0; $pass -lt 2; $pass++) {
        $table = Get-BuildLockProcessTable
        $byId = @{}; foreach ($p in $table) { $byId[[int]$p.ProcessId] = $p }
        $victims = @{}  # not [ordered]: an int key would index it by position
        foreach ($id in $RootPids) { if ($byId.ContainsKey($id)) { $victims[$id] = $true } }
        foreach ($id in @(Get-BuildLockJobPids $Job)) { $victims[$id] = $true }
        foreach ($id in @(Get-BuildLockDescendants $RootPids $table)) { $victims[$id] = $true }
        foreach ($id in @($Tracked.Keys)) { if ($byId.ContainsKey($id) -and $byId[$id].CreationDate -eq $Tracked[$id]) { $victims[$id] = $true } }
        if ($Dirs.Count) {
            foreach ($p in $table) {
                if (-not $p.ExecutablePath -or -not $p.CreationDate -or $p.CreationDate -lt $Since) { continue }
                foreach ($d in $Dirs) { if ($p.ExecutablePath.StartsWith($d, [StringComparison]::OrdinalIgnoreCase)) { $victims[[int]$p.ProcessId] = $true; break } }
            }
        }
        foreach ($id in @($victims.Keys)) {
            if ($skip.ContainsKey($id) -or -not $byId.ContainsKey($id)) { continue }
            try { Stop-Process -Id $id -Force -ErrorAction Stop; $killed.Add("$($byId[$id].Name)($id)") } catch {}
        }
        if ($pass -eq 0) { Start-Sleep -Milliseconds 500 }
    }
    return @($killed | Sort-Object -Unique)
}

function Write-BuildLockTimeoutLine([string]$Line) {
    try {
        New-Item -ItemType Directory -Force -Path $script:BuildLockRoot | Out-Null
        [IO.File]::AppendAllText((Join-Path $script:BuildLockRoot 'timeouts.log'), "$([DateTime]::UtcNow.ToString('o')) $Line`r`n")
    } catch {}
}

# One event of a hold, appended to <root>\history.jsonl for tools/lock_board.py: queued,
# acquired, released, left-queue, killed-at-limit or dead-holder-cleared. All events of one hold
# share its id (kind-pid-queue ticks). Each writer opens the file alone (write share none), so
# lines never interleave; a writer that cannot get it within 2 s drops the record, never the hold.
function Write-BuildLockHistory([string]$Root, [System.Collections.IDictionary]$Fields) {
    $rec = [ordered]@{ ts_utc = [DateTime]::UtcNow.ToString('o') }
    foreach ($k in @($Fields.Keys)) { $rec[$k] = $Fields[$k] }
    $bytes = [Text.Encoding]::UTF8.GetBytes(($rec | ConvertTo-Json -Compress) + "`n")
    for ($try = 0; $try -lt 40; $try++) {
        try {
            if (-not (Test-Path -LiteralPath $Root)) { New-Item -ItemType Directory -Force -Path $Root | Out-Null }
            $fs = [IO.File]::Open((Join-Path $Root 'history.jsonl'), 'Append', 'Write', 'Read')
            try { $fs.Write($bytes, 0, $bytes.Length) } finally { $fs.Close() }
            return
        } catch [IO.IOException] { Start-Sleep -Milliseconds 50 } catch { return }
    }
}

# The fields all events of a hold share, from its lock or queue record (or a watchdog spec).
function Get-BuildLockHistoryBase($Record, [string]$Event) {
    return [ordered]@{ event = $Event; id = $Record.id; kind = $(if ($Record.kind) { "$($Record.kind)" } else { 'build' }); pid = $Record.pid
        pid_start = $Record.pid_start; purpose = $Record.purpose; worktree = $Record.worktree; priority = [bool]$Record.priority
        limit_min = $Record.hold_minutes; queued_utc = $Record.queued_utc }
}

function Get-BuildLockSecondsSince([string]$Utc) {
    try { return [int]([DateTime]::UtcNow - [DateTime]::Parse($Utc).ToUniversalTime()).TotalSeconds } catch { return $null }
}

<#
Runs one command line (`$FilePath $Arguments`) as a child process with the console of this one
and waits for it, until $Deadline (local time; $null waits without one). On expiry it kills the
child's whole tree, including processes whose parent has already exited (the job object of this
process's hold, the descendants recorded while waiting, and processes started since from the
checkout's target/build dir) and returns exit code 124. Returns ExitCode, TimedOut, Killed,
Seconds.
#>
function Invoke-BuildLockProcess {
    param([string]$FilePath, [string]$Arguments = '', $Deadline = $null, [int]$PollSeconds = 5)
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = $FilePath; $psi.Arguments = $Arguments; $psi.UseShellExecute = $false
    $psi.WorkingDirectory = (Get-Location).ProviderPath
    $t0 = Get-Date
    $p = [System.Diagnostics.Process]::Start($psi)
    $since = $p.StartTime.AddSeconds(-1)
    $tracked = @{}
    $timedOut = $false
    while ($true) {
        $wait = $PollSeconds * 1000
        if ($null -ne $Deadline) { $wait = [Math]::Max(0, [Math]::Min($wait, [int]([datetime]$Deadline - (Get-Date)).TotalMilliseconds)) }
        if ($p.WaitForExit($wait)) { break }
        if ($null -ne $Deadline -and (Get-Date) -ge [datetime]$Deadline) { $timedOut = $true; break }
        Update-BuildLockTracked @($p.Id) $tracked
    }
    if (-not $timedOut) {
        $p.WaitForExit()
        return [pscustomobject]@{ ExitCode = $p.ExitCode; TimedOut = $false; Killed = @(); Seconds = [int]((Get-Date) - $t0).TotalSeconds }
    }
    Update-BuildLockTracked @($p.Id) $tracked
    $killed = @(Stop-BuildLockProcesses -RootPids @($p.Id) -Tracked $tracked -Job $script:BuildLockJob -Dirs (Get-BuildLockDirs) -Since $since -Except (@($script:BuildLockWatchdogPid) + @($script:BuildLockWatchdogPids)))
    [void]$p.WaitForExit(15000)
    return [pscustomobject]@{ ExitCode = 124; TimedOut = $true; Killed = $killed; Seconds = [int]((Get-Date) - $t0).TotalSeconds }
}

# Invoke-BuildLockProcess for a cmd.exe line (redirections included). The line goes through an
# environment variable: PowerShell 5.1 breaks a native argument with inner quoted paths that
# contain spaces ("C:\Program Files (x86)\...").
function Invoke-BuildLockCmdLine([string]$Line, $Deadline = $null) {
    $env:GRID_CMDLINE = $Line
    try { return Invoke-BuildLockProcess -FilePath $env:ComSpec -Arguments '/d /c %GRID_CMDLINE%' -Deadline $Deadline }
    finally { Remove-Item Env:\GRID_CMDLINE -ErrorAction SilentlyContinue }
}

# Lines worth quoting when a step hit its deadline: libtest's "has been running for over 60
# seconds" lines and nextest's "SLOW [> 60.000s]" lines (both name the hung test) and the last
# $Tail lines of the log.
function Get-BuildLockHangReport([string]$Log, [int]$Tail = 15) {
    $out = New-Object System.Collections.Generic.List[string]
    if (-not (Test-Path -LiteralPath $Log)) { return @("(no log at $Log)") }
    $slow = @(Select-String -LiteralPath $Log -Pattern 'has been running for over 60 seconds|^\s*SLOW \[' | ForEach-Object { $_.Line.Trim() })
    if ($slow.Count) { $out.Add("tests still running after 60 s ($($slow.Count)):"); foreach ($l in $slow) { $out.Add("  $l") } }
    else { $out.Add('libtest/nextest named no test running over 60 s') }
    $out.Add("last $Tail lines of ${Log}:")
    foreach ($l in @(Get-Content -LiteralPath $Log -Tail $Tail)) { $out.Add("  $l") }
    return @($out)
}

# ---- processes outside the lock -----------------------------------------------------------------
# Compilers, the port, the original, cargo test binaries and apitrace that do not descend from the
# lock holder: builds outside the lock, or a run that makes a timing measurement noisy.
function Get-BuildLockOutsideProcesses([int]$HolderPid) {
    $table = Get-BuildLockProcessTable
    $parent = @{}
    foreach ($p in $table) { $parent[[int]$p.ProcessId] = [int]$p.ParentProcessId }
    $out = @()
    foreach ($p in $table) {
        $name = "$($p.Name)"
        $kind = $null
        if ($name -in @('cargo.exe', 'rustc.exe', 'clippy-driver.exe')) { $kind = 'compiler' }
        elseif ($name -in @('grid-app.exe', 'grid.exe')) { $kind = 'game' }
        elseif ($name -match '^[a-z0-9_]+-[0-9a-f]{16}\.exe$') { $kind = 'test binary' }
        elseif ($name -match '(apitrace|retrace)') { $kind = 'apitrace' }
        if (-not $kind) { continue }
        $id = [int]$p.ProcessId; $mine = $false
        for ($i = 0; $i -lt 64 -and $id -and $HolderPid; $i++) {
            if ($id -eq $HolderPid) { $mine = $true; break }
            if (-not $parent.ContainsKey($id) -or $parent[$id] -eq $id) { break }
            $id = $parent[$id]
        }
        if (-not $mine) { $out += [pscustomobject]@{ Pid = [int]$p.ProcessId; Name = $name; Kind = $kind } }
    }
    return $out
}

# cargo/rustc processes not descended from the lock holder (builds outside the lock).
function Get-BuildLockOutsiders([int]$HolderPid) {
    return @(Get-BuildLockOutsideProcesses $HolderPid | Where-Object { $_.Kind -eq 'compiler' }).Count
}

function Format-BuildLockOutsiders($List) {
    # @($null) has one element: an empty process list arrives as $null.
    $list = @(@($List) | Where-Object { $_ })
    if (-not $list.Count) { return '' }
    $compilers = @($list | Where-Object { $_.Kind -eq 'compiler' }).Count
    $parts = @()
    if ($compilers) { $parts += "$compilers cargo/rustc" }
    foreach ($p in @($list | Where-Object { $_.Kind -ne 'compiler' })) { $parts += "$($p.Name) pid $($p.Pid)" }
    return ($parts -join ', ')
}

# True when this process or an ancestor holds the lock of $Kind (the holder sets
# GRID_BUILD_LOCK / GRID_GPU_LOCK / GRID_PUSH_LOCK to its pid; children inherit it).
function Test-BuildLockHeldByAncestor([string]$Kind = 'build') {
    $held = [Environment]::GetEnvironmentVariable($script:BuildLockEnvNames[$Kind], 'Process')
    if (-not $held) { return $false }
    $holder = Read-BuildLockFile (Join-Path (Get-BuildLockRoot $Kind) 'lock')
    if (-not $holder -or "$($holder.pid)" -ne $held) { return $false }
    return -not (Test-BuildLockRecordDead $holder)
}

<#
Seconds of [$FromUtc, $ToUtc] during which another process held the build lock: from the build
root's holds.log (finished holds) and the current holder. A GPU-lock hold reports it, so a timing
run that overlapped compilation is recognisable as noisy. Holds of $ExceptPid (this process, e.g.
-Exclusive) do not count.
#>
function Get-BuildLockBuildOverlap([datetime]$FromUtc, [datetime]$ToUtc, [int]$ExceptPid = $PID) {
    $root = $script:BuildLockRoot
    $intervals = @()
    $log = Join-Path $root 'holds.log'
    if (Test-Path -LiteralPath $log) {
        foreach ($l in @(Get-Content -LiteralPath $log -Tail 400 -ErrorAction SilentlyContinue)) {
            $f = $l -split "`t"
            if ($f.Count -lt 3 -or "$($f[1])" -eq "$ExceptPid") { continue }
            try { $end = [DateTime]::Parse($f[0]).ToUniversalTime(); $intervals += , @($end.AddSeconds(-[double]$f[2]), $end) } catch {}
        }
    }
    $lockPath = Join-Path $root 'lock'
    $holder = Read-BuildLockFile $lockPath
    if ($holder -and $holder.started_utc -and "$($holder.pid)" -ne "$ExceptPid" -and -not (Test-BuildLockRecordDead $holder)) {
        try { $intervals += , @([DateTime]::Parse($holder.started_utc).ToUniversalTime(), [DateTime]::UtcNow) } catch {}
    }
    $sum = 0.0
    foreach ($iv in $intervals) {
        $a = if ($iv[0] -gt $FromUtc) { $iv[0] } else { $FromUtc }
        $b = if ($iv[1] -lt $ToUtc) { $iv[1] } else { $ToUtc }
        if ($b -gt $a) { $sum += ($b - $a).TotalSeconds }
    }
    return [int][Math]::Min($sum, ($ToUtc - $FromUtc).TotalSeconds)
}

<#
Waits for the lock and returns a handle object for Exit-BuildLock. -TimeoutMinutes 0 waits
forever for the turn; on a timeout it throws. -HoldMinutes bounds the hold itself (must be > 0;
a long legitimate job passes a larger value explicitly): after it plus -GraceSeconds the
watchdog kills the holder's process tree and the lock is free again. The handle's Deadline is
when cooperative holders should stop their commands (Invoke-BuildLockProcess -Deadline).
-Kind picks the lock: build (compilers, the default), gpu (runs that use the GPU or measure:
tests, render smoke, A/B and timing runs) or push (push_main's rebase..push); lock order push ->
build -> gpu, so waiting for an earlier kind while holding a later one throws. -Priority queues
before every ordinary waiter (push gates; holders are never interrupted).
#>
# Disk cap (docs/DISK_USAGE.md section 9): a lock acquisition starts tools\cap_build_dirs.ps1
# -Apply -Quiet, detached and hidden, when its stamp (C:\cargo-build\cap-build-dirs\stamp) is older
# than 30 min, so C:\cargo-build stays under its cap. It costs the holder one file check and, at most
# every 30 min, one Start-Process; the cap run itself never delays it. Off under a test lock root
# (GRID_BUILD_LOCK_ROOT) and with GRID_BUILD_CAP=0.
function Start-BuildDirCap {
    if ($env:GRID_BUILD_LOCK_ROOT -or $env:GRID_BUILD_CAP -eq '0') { return }
    try {
        $capScript = Join-Path $PSScriptRoot 'cap_build_dirs.ps1'
        if (-not (Test-Path -LiteralPath $capScript)) { return }
        $stateDir = 'C:\cargo-build\cap-build-dirs'
        $stamp = Join-Path $stateDir 'stamp'
        if ((Test-Path -LiteralPath $stamp) -and ((Get-Date) - (Get-Item -LiteralPath $stamp).LastWriteTime).TotalMinutes -lt 30) { return }
        New-Item -ItemType Directory -Force -Path $stateDir | Out-Null
        [IO.File]::WriteAllText($stamp, "$PID $((Get-Date).ToString('o')) build_lock")
        Start-Process -FilePath $script:BuildLockPowerShell -WindowStyle Hidden -ArgumentList @(
            '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "`"$capScript`"", '-Apply', '-Quiet') | Out-Null
    } catch {}
}

function Enter-BuildLock {
    param(
        [string]$Purpose = 'build',
        [double]$TimeoutMinutes = 0,
        [int]$ReportSeconds = 60,
        [double]$HoldMinutes = $script:BuildLockDefaultHoldMinutes,
        [int]$GraceSeconds = $script:BuildLockDefaultGraceSeconds,
        [ValidateSet('build', 'gpu', 'push')][string]$Kind = 'build',
        [switch]$Priority
    )
    $label = "${Kind}_lock"
    $envName = $script:BuildLockEnvNames[$Kind]
    $root = Get-BuildLockRoot $Kind
    if (Test-BuildLockHeldByAncestor $Kind) {
        Write-Host "${label}: held by parent pid $([Environment]::GetEnvironmentVariable($envName, 'Process')); $Purpose runs under it and its limit"
        return [pscustomobject]@{ Stream = $null; Nested = $true; Purpose = $Purpose; Acquired = Get-Date; Deadline = $null; HoldMinutes = 0; WatchdogPid = 0
            Kind = $Kind; Root = $root; EnvName = $envName; BuildOverlapSeconds = $null }
    }
    $rank = [array]::IndexOf($script:BuildLockKinds, $Kind)
    foreach ($later in @($script:BuildLockKinds | Select-Object -Skip ($rank + 1))) {
        if (Test-BuildLockHeldByAncestor $later) {
            throw "${label}: lock order is push -> build -> gpu, but this process or its parent (pid $([Environment]::GetEnvironmentVariable($script:BuildLockEnvNames[$later], 'Process'))) holds the $later lock; release it before waiting for the $Kind lock ($Purpose)"
        }
    }
    if (-not ($HoldMinutes -gt 0)) { throw "${label}: -HoldMinutes must be > 0 (got $HoldMinutes); pass a larger explicit limit for a long job, never none" }
    $haveJobType = Initialize-BuildLockJobType
    $queueDir = Join-Path $root 'queue'
    New-Item -ItemType Directory -Force -Path $queueDir | Out-Null
    $lockPath = Join-Path $root 'lock'
    $rawTicks = [DateTime]::UtcNow.Ticks
    $me = [ordered]@{
        id = "$Kind-$PID-$rawTicks"
        pid = $PID
        pid_start = Get-BuildLockProcessStart $PID
        worktree = (Get-Location).Path
        purpose = $Purpose
        queued_utc = (Get-Date).ToUniversalTime().ToString('o')
        started_utc = $null
        hold_minutes = $HoldMinutes
        deadline_utc = $null
        watchdog_pid = $null
        job = $null
        kind = $Kind
        priority = [bool]$Priority
    }
    $ticks = $rawTicks
    if ($Priority) { $ticks -= $script:BuildLockPriorityOffset }
    $entry = Join-Path $queueDir ('{0:D19}-{1}.json' -f $ticks, $PID)
    Write-BuildLockEntry $entry ($me | ConvertTo-Json -Compress)
    Write-BuildLockHistory $root (Get-BuildLockHistoryBase $me 'queued')
    $began = Get-Date
    $lastLine = ''; $lastReport = [DateTime]::MinValue
    try {
        while ($true) {
            $queue = @(Get-BuildLockQueue $Kind)
            $pos = 0
            for ($i = 0; $i -lt $queue.Count; $i++) { if ($queue[$i].File -eq $entry) { $pos = $i; break } }
            if ($queue.Count -eq 0 -or -not ($queue | Where-Object { $_.File -eq $entry })) {
                # Our entry was removed by another process (should not happen since the fixes
                # above); write it again under its name, which keeps its place, and record it.
                Write-Host "${label}: our queue entry was removed by another process; queued again"
                Write-BuildLockEntry $entry ($me | ConvertTo-Json -Compress)
                Write-BuildLockHistory $root (Get-BuildLockHistoryBase $me 'requeued')
                Start-Sleep -Milliseconds 500; continue
            }
            if ($pos -eq 0) {
                $stale = Read-BuildLockFile $lockPath
                $fs = $null
                try { $fs = [IO.File]::Open($lockPath, 'OpenOrCreate', 'ReadWrite', 'Read') } catch { $fs = $null }
                if ($fs) {
                    if ($stale -and $stale.pid -and $stale.pid -ne $PID) {
                        Write-Host "${label}: previous holder pid $($stale.pid) [$($stale.purpose)] is gone; taking over its stale lock"
                        $ev = Get-BuildLockHistoryBase $stale 'dead-holder-cleared'
                        $ev.kind = $Kind; $ev.outcome = 'dead-holder-cleared'; $ev.hold_s = Get-BuildLockSecondsSince $stale.started_utc
                        $ev.started_utc = $stale.started_utc; $ev.cleared_by = $PID
                        Write-BuildLockHistory $root $ev
                    }
                    $acquired = Get-Date
                    $me.started_utc = $acquired.ToUniversalTime().ToString('o')
                    $deadline = $acquired.AddMinutes($HoldMinutes)
                    $me.deadline_utc = $deadline.ToUniversalTime().ToString('o')
                    # The job first (not yet joined), then the watchdog (outside the job, so a
                    # kill of the job's members never hits it), then this process joins: every
                    # process it starts from now on is a member, orphans included. A second
                    # hold's job nests inside the first (Windows 8+).
                    $jobName = "Local\grid-$Kind-lock-$PID-$($acquired.Ticks)"
                    $job = [IntPtr]::Zero
                    if ($haveJobType) { $job = [GridBuildLockJob]::Create($jobName) }
                    $watch = $null
                    try {
                        $spec = [ordered]@{ root = $root; pid = $PID; pid_start = $me.pid_start; started_utc = $me.started_utc
                            deadline_utc = $me.deadline_utc; grace_s = $GraceSeconds; job = $(if ($job -ne [IntPtr]::Zero) { $jobName } else { $null })
                            worktree = $me.worktree; purpose = $Purpose; hold_minutes = $HoldMinutes; kind = $Kind; log_root = $script:BuildLockRoot
                            id = $me.id; priority = [bool]$Priority; queued_utc = $me.queued_utc }
                        $b64 = [Convert]::ToBase64String([Text.Encoding]::UTF8.GetBytes(($spec | ConvertTo-Json -Compress)))
                        $watch = Start-Process -FilePath $script:BuildLockPowerShell -WindowStyle Hidden -PassThru -ArgumentList @(
                            '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "`"$script:BuildLockScript`"", '-Watchdog', $b64)
                    } catch { Write-Host "${label}: WARNING could not start the watchdog: $($_.Exception.Message)" }
                    # Before this process joins the job: the cap run must not be a member (killed with it).
                    Start-BuildDirCap
                    $joined = $false
                    if ($job -ne [IntPtr]::Zero) { $joined = [GridBuildLockJob]::Assign($job, $PID) }
                    if ($job -ne [IntPtr]::Zero -and -not $joined) { Write-Host "${label}: note: could not join the job object; orphaned children are found by descendant records and paths instead" }
                    if ($joined) { $script:BuildLockJob = $job }
                    $watchPid = if ($watch) { $watch.Id } else { 0 }
                    $script:BuildLockWatchdogPid = $watchPid
                    if ($watchPid) { $script:BuildLockWatchdogPids = @($script:BuildLockWatchdogPids) + @($watchPid) }
                    $me.watchdog_pid = $watchPid
                    $me.job = if ($joined) { $jobName } else { $null }
                    $bytes = [Text.Encoding]::UTF8.GetBytes(($me | ConvertTo-Json -Compress))
                    $fs.SetLength(0); $fs.Write($bytes, 0, $bytes.Length); $fs.Flush()
                    Remove-Item -LiteralPath $entry -Force -ErrorAction SilentlyContinue
                    $waited = [int]($acquired - $began).TotalSeconds
                    $outside = Format-BuildLockOutsiders (Get-BuildLockOutsideProcesses $PID)
                    $note = if ($outside) { "; outside the lock: $outside" } else { '' }
                    $prio = if ($Priority) { ' (priority)' } else { '' }
                    Write-Host "${label}: acquired for $Purpose$prio after $waited s, limit $HoldMinutes min$note"
                    [Environment]::SetEnvironmentVariable($envName, "$PID", 'Process')
                    $ev = Get-BuildLockHistoryBase $me 'acquired'
                    $ev.wait_s = $waited; $ev.started_utc = $me.started_utc; $ev.deadline_utc = $me.deadline_utc
                    Write-BuildLockHistory $root $ev
                    return [pscustomobject]@{ Record = $me; Stream = $fs; Nested = $false; Purpose = $Purpose; Acquired = $acquired; Deadline = $deadline
                        HoldMinutes = $HoldMinutes; WatchdogPid = $watchPid; WatchdogStart = $(if ($watch) { Get-BuildLockProcessStart $watch.Id } else { $null })
                        Job = $(if ($joined) { $job } else { [IntPtr]::Zero }); Kind = $Kind; Root = $root; EnvName = $envName; Waited = $waited; BuildOverlapSeconds = $null }
                }
            }
            $holder = Read-BuildLockFile $lockPath
            $line = "${label}: waiting for $Purpose, queue position $($pos + 1) of $($queue.Count); lock held by $(Format-BuildLockHolder $holder)"
            if ($line -ne $lastLine -or ((Get-Date) - $lastReport).TotalSeconds -ge $ReportSeconds) {
                Write-Host $line; $lastLine = $line; $lastReport = Get-Date
            }
            if ($TimeoutMinutes -gt 0 -and ((Get-Date) - $began).TotalMinutes -ge $TimeoutMinutes) {
                throw "${label}: gave up after $TimeoutMinutes min waiting for $Purpose"
            }
            Start-Sleep -Seconds 3
        }
    } catch {
        $err = $_
        Remove-Item -LiteralPath $entry -Force -ErrorAction SilentlyContinue
        $ev = Get-BuildLockHistoryBase $me 'left-queue'
        $ev.wait_s = [int]((Get-Date) - $began).TotalSeconds
        $ev.outcome = if ("$err" -match 'gave up after') { 'timed-out-in-queue' } else { 'left-queue' }
        $ev.note = "$err"
        Write-BuildLockHistory $root $ev
        throw $err
    }
}

# Gives the lock back. A gpu hold also records in its handle (BuildOverlapSeconds), its release
# line and the gpu holds.log how long other processes held the build lock during it.
# -ExitCode and -Outcome go to history.jsonl: the outcome is -Outcome if given, else ok for exit
# code 0, failed for another code, and released when the caller passes neither.
function Exit-BuildLock($Lock, $ExitCode = $null, [string]$Outcome = '') {
    if (-not $Lock -or $Lock.Nested -or -not $Lock.Stream) { return }
    $kind = if ($Lock.Kind) { $Lock.Kind } else { 'build' }
    $label = "${kind}_lock"
    $root = if ($Lock.Root) { $Lock.Root } else { $script:BuildLockRoot }
    $envName = if ($Lock.EnvName) { $Lock.EnvName } else { 'GRID_BUILD_LOCK' }
    if ($Lock.WatchdogPid -and $Lock.WatchdogStart -and (Get-BuildLockProcessStart $Lock.WatchdogPid) -eq $Lock.WatchdogStart) {
        Stop-Process -Id $Lock.WatchdogPid -Force -ErrorAction SilentlyContinue
    }
    $script:BuildLockWatchdogPids = @($script:BuildLockWatchdogPids | Where-Object { $_ -ne $Lock.WatchdogPid })
    # cargo test binaries started under this hold must not outlive it (one kept a timing script's
    # wait busy for hours on 2026-11-23); other leftovers are only named.
    $leftover = @()
    if ($Lock.Job -and $Lock.Job -ne [IntPtr]::Zero) {
        $table = Get-BuildLockProcessTable
        $byId = @{}; foreach ($p in $table) { $byId[[int]$p.ProcessId] = $p }
        foreach ($id in @(Get-BuildLockJobPids $Lock.Job)) {
            if ($id -eq $PID -or -not $byId.ContainsKey($id) -or $id -in @($script:BuildLockWatchdogPids)) { continue }
            $name = "$($byId[$id].Name)"
            if ($name -match '^[a-z0-9_]+-[0-9a-f]{16}\.exe$') {
                Stop-Process -Id $id -Force -ErrorAction SilentlyContinue
                $leftover += "$name($id) killed"
            } elseif ($name -notin @('conhost.exe')) { $leftover += "$name($id) still running" }
        }
    }
    try { $Lock.Stream.SetLength(0) } catch {}
    $Lock.Stream.Close()
    $Lock.Stream = $null
    $script:BuildLockWatchdogPid = 0
    if ([Environment]::GetEnvironmentVariable($envName, 'Process') -eq "$PID") { [Environment]::SetEnvironmentVariable($envName, $null, 'Process') }
    $held = [int]((Get-Date) - $Lock.Acquired).TotalSeconds
    $overlapCol = ''; $overlapNote = ''
    if ($kind -eq 'gpu') {
        $overlap = Get-BuildLockBuildOverlap $Lock.Acquired.ToUniversalTime() ([DateTime]::UtcNow)
        $Lock | Add-Member -Force -NotePropertyName BuildOverlapSeconds -NotePropertyValue $overlap
        $overlapCol = "`t$overlap"
        $overlapNote = "; the build lock was held by others for $overlap s of it"
    }
    try {
        [IO.File]::AppendAllText((Join-Path $root 'holds.log'),
            ("{0}`t{1}`t{2}`t{3}`t{4}`t{5}{6}`r`n" -f [DateTime]::UtcNow.ToString('o'), $PID, $held, $Lock.HoldMinutes, $Lock.Purpose, (Get-Location).Path, $overlapCol))
    } catch {}
    if ($Lock.Record) {
        $ev = Get-BuildLockHistoryBase $Lock.Record 'released'
        $ev.started_utc = $Lock.Record.started_utc; $ev.wait_s = $Lock.Waited; $ev.hold_s = $held
        $ev.exit_code = if ($null -ne $ExitCode) { [int]$ExitCode } else { $null }
        $ev.outcome = if ($Outcome) { $Outcome } elseif ($null -eq $ExitCode) { 'released' } elseif ([int]$ExitCode -eq 0) { 'ok' } else { 'failed' }
        if ($kind -eq 'gpu') { $ev.build_overlap_s = $overlap }
        if ($leftover.Count) { $ev.note = "processes started under it: $($leftover -join ', ')" }
        Write-BuildLockHistory $root $ev
    }
    $note = if ($leftover.Count) { "; processes started under it: $($leftover -join ', ')" } else { '' }
    Write-Host "${label}: released by $($Lock.Purpose) after $held s (limit $($Lock.HoldMinutes) min)$overlapNote$note"
}

function Show-BuildLockStatus {
    foreach ($kind in @('build', 'gpu', 'push')) {
        $label = "${kind}_lock"
        $root = Get-BuildLockRoot $kind
        $lockPath = Join-Path $root 'lock'
        $holder = Read-BuildLockFile $lockPath
        $free = $true
        if (Test-Path -LiteralPath $lockPath) {
            try { $fs = [IO.File]::Open($lockPath, 'Open', 'ReadWrite', 'Read'); $fs.Close() } catch { $free = $false }
        }
        if ($free) { Write-Output "${label}: free" }
        else {
            Write-Output "${label}: held by $(Format-BuildLockHolder $holder)"
            if ($holder -and $holder.deadline_utc) {
                $over = ((Get-Date).ToUniversalTime() - [DateTime]::Parse($holder.deadline_utc).ToUniversalTime()).TotalMinutes
                if ($over -gt 0) {
                    $wd = if ($holder.watchdog_pid -and (Get-BuildLockProcessStart ([int]$holder.watchdog_pid))) { "watchdog pid $($holder.watchdog_pid) running" } else { 'no watchdog running' }
                    Write-Output ("${label}: OVER LIMIT by {0:N1} min ({1})" -f $over, $wd)
                }
            } elseif ($holder) { Write-Output "${label}: holder records no limit (an older build_lock.ps1)" }
        }
        $i = 0
        foreach ($q in @(Get-BuildLockQueue $kind)) {
            $i++
            $prio = if ($q.Record.priority) { ' priority' } else { '' }
            Write-Output ("  {0}. pid {1} [{2}]{5} in {3}, queued {4}" -f $i, $q.Record.pid, $q.Record.purpose, $q.Record.worktree, $q.Record.queued_utc, $prio)
        }
        if ($kind -eq 'build') {
            $outside = Format-BuildLockOutsiders (Get-BuildLockOutsideProcesses $(if ($holder -and -not $free) { [int]$holder.pid } else { 0 }))
            if ($outside) { Write-Output "build_lock: outside the lock: $outside" }
        }
    }
}

# The watchdog of one hold (started by Enter-BuildLock; not for direct use).
function Invoke-BuildLockWatchdog([string]$Spec) {
    $s = ConvertFrom-BuildLockJson ([Text.Encoding]::UTF8.GetString([Convert]::FromBase64String($Spec)))
    # timeouts.log of every kind is the build root's (older specs have no log_root).
    $script:BuildLockRoot = if ($s.log_root) { $s.log_root } else { $s.root }
    $kindLabel = if ($s.kind -and $s.kind -ne 'build') { " $($s.kind)" } else { '' }
    $lockPath = Join-Path $s.root 'lock'
    $deadline = [DateTime]::Parse($s.deadline_utc).ToUniversalTime().AddSeconds([int]$s.grace_s)
    try { $holder = Get-Process -Id ([int]$s.pid) -ErrorAction Stop } catch { return }
    if ($holder.StartTime.ToUniversalTime().ToString('o') -ne $s.pid_start) { return }
    $job = [IntPtr]::Zero
    $tracked = @{}
    $haveJobType = $false
    $sameHold = {
        $r = Read-BuildLockFile $lockPath
        return ($r -and "$($r.pid)" -eq "$($s.pid)" -and $r.pid_start -eq $s.pid_start -and $r.started_utc -eq $s.started_utc)
    }
    while ($true) {
        if ($s.job -and $job -eq [IntPtr]::Zero) {
            if (-not $haveJobType) { $haveJobType = Initialize-BuildLockJobType }
            if ($haveJobType) { $job = [GridBuildLockJob]::Open($s.job) }
        }
        $left = ($deadline - [DateTime]::UtcNow).TotalMilliseconds
        if ($left -le 0) { break }
        if ($holder.WaitForExit([int][Math]::Min(10000, $left))) { return }
        if (-not (& $sameHold)) { return }
        # Without a job, record the descendants so orphans stay known.
        if ($job -eq [IntPtr]::Zero) { Update-BuildLockTracked @([int]$s.pid) $tracked }
    }
    if (-not (& $sameHold)) { return }
    $since = [DateTime]::Parse($s.started_utc).ToLocalTime()
    $dirs = @(Get-BuildLockDirs $s.worktree)
    $killed = @()
    if ($job -ne [IntPtr]::Zero) {
        $names = @{}; foreach ($p in Get-BuildLockProcessTable) { $names[[int]$p.ProcessId] = $p.Name }
        $killed += @(Get-BuildLockJobPids $job | ForEach-Object { "$($names[$_])($_)" })
        [void][GridBuildLockJob]::Terminate($job, 124)
    }
    $killed = @(@($killed) + @(Stop-BuildLockProcesses -RootPids @([int]$s.pid) -Tracked $tracked -Job $job -Dirs $dirs -Since $since) | Sort-Object -Unique)
    $free = $holder.WaitForExit(15000)
    $held = '{0:N1}' -f ([DateTime]::UtcNow - [DateTime]::Parse($s.started_utc).ToUniversalTime()).TotalMinutes
    Write-BuildLockTimeoutLine ("watchdog: pid {0} [{1}] in {2} held the{9} lock {3} min, limit {4} min + {5} s grace; killed {6} process(es): {7}; lock {8}" -f
        $s.pid, $s.purpose, $s.worktree, $held, $s.hold_minutes, $s.grace_s, $killed.Count, ($killed -join ' '), $(if ($free) { 'free' } else { 'STILL HELD (holder did not exit)' }), $kindLabel)
    $ev = Get-BuildLockHistoryBase $s 'killed-at-limit'
    $ev.started_utc = $s.started_utc; $ev.hold_s = Get-BuildLockSecondsSince $s.started_utc; $ev.outcome = 'killed-at-limit'
    $ev.killed = $killed.Count; $ev.lock_free = [bool]$free
    Write-BuildLockHistory $s.root $ev
}

function Expand-CargoAlias {
    # A worktree under C:\Dev\Reassembly\.claude\worktrees also reads the main checkout's
    # .cargo/config.toml, and cargo joins the two alias arrays: `cargo td` then fails with
    # "the argument '--lib' cannot be used multiple times" (docs/TOOLCHAIN.md, P9). The
    # wrapper expands an array alias of this checkout's own config itself, so cargo gets the
    # builtin command. Other arguments and unknown aliases pass unchanged.
    param([string[]]$CargoArgs, [string]$ConfigPath = (Join-Path (Split-Path $PSScriptRoot -Parent) '.cargo\config.toml'))
    if ($CargoArgs.Count -eq 0 -or -not (Test-Path $ConfigPath)) { return ,$CargoArgs }
    $inAlias = $false
    foreach ($line in Get-Content $ConfigPath) {
        if ($line -match '^\s*\[(.+)\]\s*$') { $inAlias = ($Matches[1].Trim() -eq 'alias'); continue }
        if (-not $inAlias) { continue }
        if ($line -match '^\s*([A-Za-z0-9_-]+)\s*=\s*\[(.*)\]\s*$' -and $Matches[1] -eq $CargoArgs[0]) {
            $expanded = @([regex]::Matches($Matches[2], '"([^"]*)"') | ForEach-Object { $_.Groups[1].Value })
            return ,@($expanded + @($CargoArgs | Select-Object -Skip 1))
        }
    }
    return ,$CargoArgs
}

# One argument quoted for CreateProcess (the MSVC runtime's parsing rules).
function ConvertTo-BuildLockArgument([string]$Arg) {
    if ($Arg.Length -and $Arg -notmatch '[\s"]') { return $Arg }
    $sb = New-Object System.Text.StringBuilder; [void]$sb.Append('"'); $slashes = 0
    foreach ($ch in $Arg.ToCharArray()) {
        if ($ch -eq '\') { $slashes++; continue }
        if ($ch -eq '"') { [void]$sb.Append('\' * (2 * $slashes + 1)); [void]$sb.Append('"') }
        else { [void]$sb.Append('\' * $slashes); [void]$sb.Append($ch) }
        $slashes = 0
    }
    [void]$sb.Append('\' * (2 * $slashes)); [void]$sb.Append('"')
    return $sb.ToString()
}

# ---- wrapper mode: powershell -File tools\build_lock.ps1 [-Status] [-Gpu [-Exclusive]] [-Priority] [-HoldMinutes N] COMMAND ARGS... --
if ($MyInvocation.InvocationName -ne '.') {
    $ErrorActionPreference = 'Stop'
    $rest = @($args)
    if ($rest.Count -eq 2 -and $rest[0] -eq '-Watchdog') { Invoke-BuildLockWatchdog $rest[1]; exit 0 }
    if ($rest.Count -eq 1 -and $rest[0] -eq '-Status') { Show-BuildLockStatus; exit 0 }
    $hold = $script:BuildLockDefaultHoldMinutes
    $grace = $script:BuildLockDefaultGraceSeconds
    $gpu = $false; $exclusive = $false; $priority = $false
    while ($rest.Count -ge 1) {
        if ($rest[0] -in @('-Gpu', '-Exclusive', '-Priority')) {
            switch ($rest[0]) { '-Gpu' { $gpu = $true } '-Exclusive' { $exclusive = $true } '-Priority' { $priority = $true } }
            $rest = @($rest | Select-Object -Skip 1); continue
        }
        if ($rest.Count -ge 2 -and $rest[0] -in @('-HoldMinutes', '-GraceSeconds')) {
            $v = 0.0
            if (-not [double]::TryParse("$($rest[1])", [Globalization.NumberStyles]::Float, [Globalization.CultureInfo]::InvariantCulture, [ref]$v)) { Write-Error "build_lock: $($rest[0]) needs a number, got '$($rest[1])'"; exit 2 }
            if ($rest[0] -eq '-HoldMinutes') { $hold = $v } else { $grace = [int]$v }
            $rest = @($rest | Select-Object -Skip 2); continue
        }
        break
    }
    if ($exclusive -and -not $gpu) { Write-Error 'build_lock: -Exclusive goes with -Gpu (build lock, then GPU lock)'; exit 2 }
    if ($rest.Count -gt 0 -and $rest[0] -eq '--') { $rest = @($rest | Select-Object -Skip 1) }
    if ($rest.Count -eq 0) { Write-Error 'usage: build_lock.ps1 [-Status] [-Gpu [-Exclusive]] [-Priority] [-HoldMinutes N] [-GraceSeconds N] COMMAND [ARGS...]'; exit 2 }
    if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) { $env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH" }
    $command = $rest[0]
    $commandArgs = @($rest | Select-Object -Skip 1)
    if ($command -eq 'cargo') { $commandArgs = Expand-CargoAlias $commandArgs }
    $resolved = Get-Command $command -CommandType Application, ExternalScript -ErrorAction SilentlyContinue | Select-Object -First 1
    if (-not $resolved) { Write-Error "build_lock: '$command' is not an executable or a script"; exit 2 }
    $argText = (@($commandArgs | ForEach-Object { ConvertTo-BuildLockArgument "$_" }) -join ' ')
    if ($resolved.CommandType -eq 'ExternalScript') {
        $file = $script:BuildLockPowerShell
        $argText = "-NoProfile -ExecutionPolicy Bypass -File $(ConvertTo-BuildLockArgument $resolved.Source) $argText"
    } else { $file = $resolved.Source }
    $purpose = ("$command " + ($commandArgs -join ' ')).Trim()
    if ($gpu -and $command -eq 'cargo' -and $commandArgs.Count -and $commandArgs[0] -in @('build', 'check', 'clippy', 'doc')) {
        Write-Host "build_lock: note: cargo $($commandArgs[0]) compiles; it belongs under the build lock, not -Gpu"
    }
    $locks = New-Object System.Collections.Generic.List[object]
    $code = 1
    try {
        if (-not $gpu -or $exclusive) { $locks.Add((Enter-BuildLock -Purpose $purpose -HoldMinutes $hold -GraceSeconds $grace -Priority:$priority)) }
        if ($gpu) { $locks.Add((Enter-BuildLock -Kind gpu -Purpose $purpose -HoldMinutes $hold -GraceSeconds $grace -Priority:$priority)) }
        $deadline = $null
        foreach ($l in $locks) { if ($l.Deadline -and (-not $deadline -or $l.Deadline -lt $deadline)) { $deadline = $l.Deadline } }
        $ErrorActionPreference = 'Continue'
        $r = Invoke-BuildLockProcess -FilePath $file -Arguments $argText -Deadline $deadline
        $code = $r.ExitCode
        if ($r.TimedOut) {
            Write-BuildLockTimeoutLine ("wrapper: pid {0} [{1}] in {2} reached its limit of {3} min; killed {4} process(es): {5}" -f $PID, $purpose, (Get-Location).Path, $hold, $r.Killed.Count, ($r.Killed -join ' '))
        }
    } finally {
        $exitCode = if ($r) { $r.ExitCode } else { $null }
        $outcome = if ($r -and $r.TimedOut) { 'killed-at-limit' } elseif (-not $r) { 'error' } else { '' }
        for ($i = $locks.Count - 1; $i -ge 0; $i--) { Exit-BuildLock $locks[$i] $exitCode $outcome }
    }
    if ($r -and $r.TimedOut) {
        Write-Host ("build_lock: TIMEOUT {0} ran {1} s, over its limit of {2} min; killed {3} process(es) ({4}); lock released; exit 124; logged in {5}" -f
            $purpose, $r.Seconds, $hold, $r.Killed.Count, ($r.Killed -join ' '), (Join-Path $script:BuildLockRoot 'timeouts.log'))
    }
    exit $code
}
