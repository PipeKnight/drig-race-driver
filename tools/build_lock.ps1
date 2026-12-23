<#
.SYNOPSIS
The machine-wide build lock: one cargo build at a time by day, up to 3 at night under a memory guard (docs/TOOLCHAIN.md, "Build lock").

.DESCRIPTION
The PC is memory-bound (32 GiB RAM, commit limit 67 GiB with the pagefile): too many release
builds at once push it into paging. Every script that builds takes this lock first, and so
should ad-hoc cargo commands of the sessions:

    powershell -NoProfile -File tools\build_lock.ps1 cargo build --release -p grid-app
    powershell -NoProfile -File tools\build_lock.ps1 -HoldMinutes 240 cargo run --release -p grid-tools --bin grid-soak -- long
    (Bash:  powershell.exe -NoProfile -File tools/build_lock.ps1 cargo clippy --release -p grid-app -- -D warnings)

Three locks, one per resource (F994 items 1 and 3):
- build (the default): compiling. cargo build, check, clippy, doc and `cargo test --no-run`.
- gpu (-Gpu): running what was built when the run uses the GPU or measures time: test runs,
  render smoke, captures, A/B and timing runs. It does not wait for compiles, so a measurement
  may overlap another session's build; the release line and the gpu holds.log (7th column) say
  for how many seconds. A timing run that needs a quiet machine adds -Exclusive: it waits for its
  turn in the gpu queue without holding anything, so others go on compiling, then takes every
  build slot and the gpu lock together (Enter-BuildLockExclusive).
      powershell -NoProfile -File tools\build_lock.ps1 -Gpu -HoldMinutes 20 target\release\grid-app.exe ...
      powershell -NoProfile -File tools\build_lock.ps1 -Gpu -Exclusive -HoldMinutes 30 py -I tools\some_ab_run.py ...
- push (Enter-BuildLock -Kind push): push_main's rebase..push.
Build slots (night mode): the build lock admits 1 holder by day and up to 3 at night
(Get-BuildLockSlots): the automatic window (slots.json night_start..night_end, default
00:00-12:00 local) gives night_slots (default 2, at most 3); `-Night on [-Hours N] [-Slots N]`
switches night mode on until the next 12:00 (or for N hours); `-Night off` ends it at once and
keeps the automatic window off until the next 12:00. A 2nd or 3rd holder also needs commit
headroom (Get-BuildLockAdmission, the memory guard); the first slot is never gated. -AllSlots
(and -Gpu -Exclusive, once it is first for the gpu) waits until no slot is held and takes them
all; every waiter behind it waits. The gpu and push locks always have one holder.
      powershell -NoProfile -File tools\build_lock.ps1 -Night on
      powershell -NoProfile -File tools\build_lock.ps1 -Night off
A push gate that compiles now and will test on the gpu next leaves a reservation
(New-BuildLockGpuReservation, prepush -Priority): a run with a limit above
$BuildLockYieldMinutes min that has not started yet lets that gate go first, once.
Quiet mode, for playing a game while DRIG builds: `-Quiet on [-Hours N]` (default 6 h) keeps every
DRIG build and test on the efficiency cores (tools\full_speed.ps1), allows one build at a time and
starts no long gpu run and no -Gpu -Exclusive measurement; a push gate's own short gpu tests still
run. Hold limits are three times as long for a run that starts in it. `-Quiet off` ends it at once.
Running holders go on (on the efficiency cores).
      powershell -NoProfile -File tools\build_lock.ps1 -Quiet on
      powershell -NoProfile -File tools\build_lock.ps1 -Quiet off
Every lock request also starts tools\full_speed.ps1 when it does not run: it keeps Windows from
throttling DRIG's builds and tests to the efficiency cores (GRID_FULL_SPEED=0 turns that off).
Lock order is push -> build -> gpu: a holder of a later lock that asks for an earlier one is
refused, so no two holders wait for each other. -Priority (push gates: prepush -Priority, which
push_main passes) queues before every ordinary waiter; a holder is never interrupted. Old
clients sort priority entries first too (their names are smaller). One build-lock queue entry
per git checkout (owner, 15 December 2026): an ordinary waiter whose checkout already has an
entry in the queue waits outside it until that entry leaves, so one checkout cannot take
several places in a row; -Priority and -AllSlots waiters and folders outside a checkout are
exempt.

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
- `lock` (slot 1; `lock.2` and `lock.3` are slots 2 and 3 of the build lock, which older copies
  of this script do not know: they only ever take `lock`, at the queue head): the holder keeps
  this file open with no write sharing. Windows closes the handle when
  the holder dies, so a crashed holder never leaves a stuck lock. Its content (JSON: pid,
  process start time, worktree, purpose, start time, hold limit, deadline, watchdog pid) is for
  the waiters and -Status to print; a leftover file from a dead pid is reported as stale and
  taken over.
- `slots.json` (optional settings), `night.json` (the -Night override with its expiry) and
  `quiet.json` (quiet mode with its expiry) in the build root: see Get-BuildLockSlotConfig,
  Set-BuildLockNight and Set-BuildLockQuiet. `single\<pid>.json`: a live
  build outside the lock (build_seed.ps1) that holds the build lock at 1 slot.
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
# Build slots: at most this many build holders at once (files lock, lock.2, lock.3).
$script:BuildLockMaxSlots = 3
# Memory guard of the 2nd and 3rd slot (slots.json min_headroom_gib, ramp_minutes): see
# Get-BuildLockAdmission and docs/TOOLCHAIN.md "Build lock" for the measurement behind them
# (2026-12-09: a release grid-app build peaks at 7.0 GiB private commit 7-11 min into its hold;
# the largest holder seen, a perf run, at 11.0 GiB).
$script:BuildLockDefaultMinHeadroomGiB = 16
$script:BuildLockDefaultRampMinutes = 12

function Get-BuildLockProcessStart([int]$ProcessId) {
    try {
        $p = Get-Process -Id $ProcessId -ErrorAction Stop
        return $p.StartTime.ToUniversalTime().ToString('o')
    } catch { return $null }
}

# A record (lock content or queue entry) whose process is gone or was replaced.
# Deletes a lock or queue file and says whether this call removed it. Several waiters clean the
# same stale queue entry at once; under PowerShell 5.1 Remove-Item throws a terminating "An object at
# the specified path ... does not exist" when another process deleted the file first, whatever
# -ErrorAction says. The throw ended the waiter, its own entry went stale, and the next cleaners
# raced on that one: on 10 December 2026 one race emptied the queue of every waiting session.
function Remove-BuildLockFile([string]$Path) {
    try { if (-not [IO.File]::Exists($Path)) { return $false }; [IO.File]::Delete($Path); return $true } catch { return $false }
}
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

# ---- build slots (night mode, docs/TOOLCHAIN.md "Build lock") ----------------------------------
# Slot n of the build lock is the file `lock` (n = 1, the only file older copies of this script
# know) or `lock.<n>` (n = 2, 3). The gpu and push locks have one slot, `lock`.
function Get-BuildLockSlotFile([string]$Root, [int]$Slot) {
    if ($Slot -le 1) { return (Join-Path $Root 'lock') }
    return (Join-Path $Root "lock.$Slot")
}

# Live holder records of a lock, one object per held slot file: Slot, File, Record. An all-slots
# holder appears once per slot. A record of a dead pid (crash; the handle is closed) or an empty
# file (released) is no holder.
function Get-BuildLockHolders([string]$Kind = 'build') {
    $root = Get-BuildLockRoot $Kind
    $n = if ($Kind -eq 'build') { $script:BuildLockMaxSlots } else { 1 }
    $out = @()
    for ($s = 1; $s -le $n; $s++) {
        $f = Get-BuildLockSlotFile $root $s
        if (-not (Test-Path -LiteralPath $f)) { continue }
        $r = Read-BuildLockFile $f
        if ($r -and -not (Test-BuildLockRecordDead $r)) { $out += [pscustomobject]@{ Slot = $s; File = $f; Record = $r } }
    }
    return $out
}

function Initialize-BuildLockMemType {
    if ('GridBuildLockMem' -as [type]) { return $true }
    try {
        Add-Type -ErrorAction Stop -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class GridBuildLockMem {
    [StructLayout(LayoutKind.Sequential)] public struct MEMORYSTATUSEX {
        public uint dwLength; public uint dwMemoryLoad; public ulong ullTotalPhys; public ulong ullAvailPhys;
        public ulong ullTotalPageFile; public ulong ullAvailPageFile; public ulong ullTotalVirtual; public ulong ullAvailVirtual; public ulong ullAvailExtendedVirtual; }
    [DllImport("kernel32.dll", SetLastError = true)] static extern bool GlobalMemoryStatusEx(ref MEMORYSTATUSEX m);
    // total phys, avail phys, commit limit, commit headroom (limit - committed)
    public static ulong[] Status() {
        MEMORYSTATUSEX m = new MEMORYSTATUSEX(); m.dwLength = (uint)Marshal.SizeOf(typeof(MEMORYSTATUSEX));
        if (!GlobalMemoryStatusEx(ref m)) return new ulong[0];
        return new ulong[] { m.ullTotalPhys, m.ullAvailPhys, m.ullTotalPageFile, m.ullAvailPageFile };
    }
}
'@
        return $true
    } catch { return $false }
}

# The system commit: CommitLimit, CommittedBytes, Headroom (= limit - committed, the memory guard's
# number), TotalPhys and AvailableBytes, in bytes (GlobalMemoryStatusEx: ullTotalPageFile is the
# commit limit, ullAvailPageFile the headroom). Under a test lock root (GRID_BUILD_LOCK_ROOT)
# GRID_BUILD_LOCK_TEST_HEADROOM_GIB replaces the headroom.
function Get-BuildLockCommit {
    $m = @()
    if (Initialize-BuildLockMemType) { $m = @([GridBuildLockMem]::Status()) }
    $o = if ($m.Count -eq 4) {
        [pscustomobject]@{ TotalPhys = [double]$m[0]; AvailableBytes = [double]$m[1]; CommitLimit = [double]$m[2]; Headroom = [double]$m[3]; CommittedBytes = [double]$m[2] - [double]$m[3] }
    } else {
        $os = Get-CimInstance Win32_OperatingSystem
        [pscustomobject]@{ TotalPhys = $os.TotalVisibleMemorySize * 1KB; AvailableBytes = $os.FreePhysicalMemory * 1KB; CommitLimit = $os.TotalVirtualMemorySize * 1KB
            Headroom = $os.FreeVirtualMemory * 1KB; CommittedBytes = ($os.TotalVirtualMemorySize - $os.FreeVirtualMemory) * 1KB }
    }
    if ($env:GRID_BUILD_LOCK_ROOT -and $env:GRID_BUILD_LOCK_TEST_HEADROOM_GIB) { $o.Headroom = [double]$env:GRID_BUILD_LOCK_TEST_HEADROOM_GIB * 1GB }
    return $o
}

# Local time; under a test lock root GRID_BUILD_LOCK_TEST_NOW (a local time such as
# 2026-12-10T03:00) replaces it.
function Get-BuildLockNow {
    if ($env:GRID_BUILD_LOCK_ROOT -and $env:GRID_BUILD_LOCK_TEST_NOW) { return [DateTime]::Parse($env:GRID_BUILD_LOCK_TEST_NOW, [Globalization.CultureInfo]::InvariantCulture) }
    return Get-Date
}

# slots.json in the build root (optional; every key optional): night_slots (default 2, clamped to
# 1..3), night_start/night_end (local "HH:mm", default 00:00-12:00), min_headroom_gib (the
# memory guard, default $BuildLockDefaultMinHeadroomGiB) and ramp_minutes (default
# $BuildLockDefaultRampMinutes; a holder younger than this has not reached its peak yet).
function Get-BuildLockSlotConfig {
    $c = [ordered]@{ night_slots = 2; night_start = '00:00'; night_end = '12:00'; min_headroom_gib = $script:BuildLockDefaultMinHeadroomGiB; ramp_minutes = $script:BuildLockDefaultRampMinutes; file = $null }
    $f = Join-Path $script:BuildLockRoot 'slots.json'
    if (Test-Path -LiteralPath $f) {
        $r = Read-BuildLockFile $f
        if ($r) {
            $c.file = $f
            foreach ($k in @('night_slots', 'night_start', 'night_end', 'min_headroom_gib', 'ramp_minutes')) { if ($null -ne $r.$k -and "$($r.$k)" -ne '') { $c[$k] = $r.$k } }
        }
    }
    $c.night_slots = [Math]::Max(1, [Math]::Min($script:BuildLockMaxSlots, [int]$c.night_slots))
    $c.min_headroom_gib = [double]$c.min_headroom_gib; $c.ramp_minutes = [double]$c.ramp_minutes
    return [pscustomobject]$c
}

# The next local time >= $Now (strictly after, with -After) whose clock time is $Clock ("HH:mm").
function Get-BuildLockNextClock([datetime]$Now, [string]$Clock, [switch]$After) {
    $ts = [TimeSpan]::Parse($Clock)
    $t = $Now.Date + $ts
    if ($t -lt $Now -or ($After -and $t -eq $Now)) { $t = $t.AddDays(1) }
    return $t
}

function Test-BuildLockInWindow([datetime]$Now, [string]$Start, [string]$End) {
    $s = [TimeSpan]::Parse($Start); $e = [TimeSpan]::Parse($End); $t = $Now.TimeOfDay
    if ($s -eq $e) { return $false }
    if ($s -lt $e) { return ($t -ge $s -and $t -lt $e) }
    return ($t -ge $s -or $t -lt $e)
}

<#
How many build slots there are now: Slots, Mode (day, quiet, night-auto, night-manual), Until (local
time the mode ends, $null for day without an override), Note, Config. In order:
- a live build_seed (single\<pid>.json, Enter-BuildLockSingle): 1 slot, mode day;
- quiet.json (build_lock.ps1 -Quiet on): 1 slot until its expiry;
- night.json (build_lock.ps1 -Night on|off): "on" gives its slots until its expiry (night-manual);
  "off" keeps 1 slot and suppresses the automatic window until its expiry;
- the automatic window (slots.json night_start..night_end, default 00:00-12:00): night_slots;
- otherwise 1 slot (day).
An expired night.json counts as absent.
#>
function Get-BuildLockSlots {
    $cfg = Get-BuildLockSlotConfig
    $now = Get-BuildLockNow
    $root = $script:BuildLockRoot
    $singleDir = Join-Path $root 'single'
    if (Test-Path -LiteralPath $singleDir) {
        foreach ($f in @(Get-ChildItem -LiteralPath $singleDir -Filter '*.json' -File -ErrorAction SilentlyContinue)) {
            $r = Read-BuildLockFile $f.FullName
            if ($r -and -not (Test-BuildLockRecordDead $r)) {
                return [pscustomobject]@{ Slots = 1; Mode = 'day'; Until = $null; Note = "held at 1 slot while pid $($r.pid) [$($r.purpose)] runs outside the lock"; Config = $cfg }
            }
        }
    }
    $quiet = Get-BuildLockQuiet
    if ($quiet) { return [pscustomobject]@{ Slots = 1; Mode = 'quiet'; Until = $quiet.Until; Note = "build_lock.ps1 -Quiet on at $($quiet.Set)"; Config = $cfg } }
    $ov = Read-BuildLockFile (Join-Path $root 'night.json')
    if ($ov -and $ov.until_utc) {
        $until = $null
        try { $until = [DateTime]::Parse($ov.until_utc, [Globalization.CultureInfo]::InvariantCulture, [Globalization.DateTimeStyles]::RoundtripKind).ToLocalTime() } catch {}
        if ($until -and $now -lt $until) {
            if ($ov.mode -eq 'on') {
                $n = [Math]::Max(1, [Math]::Min($script:BuildLockMaxSlots, [int]$ov.slots))
                return [pscustomobject]@{ Slots = $n; Mode = 'night-manual'; Until = $until; Note = "build_lock.ps1 -Night on at $($ov.set_local)"; Config = $cfg }
            }
            if ($ov.mode -eq 'off') {
                return [pscustomobject]@{ Slots = 1; Mode = 'day'; Until = $until; Note = "night mode off (build_lock.ps1 -Night off at $($ov.set_local)); the automatic window stays off until then"; Config = $cfg }
            }
        }
    }
    if ($cfg.night_slots -gt 1 -and (Test-BuildLockInWindow $now $cfg.night_start $cfg.night_end)) {
        return [pscustomobject]@{ Slots = $cfg.night_slots; Mode = 'night-auto'; Until = (Get-BuildLockNextClock $now $cfg.night_end -After); Note = "automatic window $($cfg.night_start)-$($cfg.night_end)"; Config = $cfg }
    }
    return [pscustomobject]@{ Slots = 1; Mode = 'day'; Until = $null; Note = "automatic night window $($cfg.night_start)-$($cfg.night_end)"; Config = $cfg }
}

<#
build_lock.ps1 -Night on [-Hours N] [-Slots N] | off. On: night.json with mode on, the slot count
(default slots.json night_slots, at most 3) and an expiry: -Hours from now, else the next end of
the automatic window (12:00). Off: night.json with mode off until the next end of the window, so
night mode ends at once and the automatic window stays off for the rest of that night/morning.
Holders admitted before keep their slots; nobody is interrupted.
#>
function Set-BuildLockNight([string]$State, [double]$Hours = 0, [int]$Slots = 0) {
    $cfg = Get-BuildLockSlotConfig
    $now = Get-BuildLockNow
    if ($State -eq 'on') {
        $n = if ($Slots -gt 0) { $Slots } else { $cfg.night_slots }
        if ($n -gt $script:BuildLockMaxSlots) { throw "build_lock: -Slots $n is over the maximum of $script:BuildLockMaxSlots" }
        if ($n -lt 1) { throw "build_lock: -Slots must be 1..$script:BuildLockMaxSlots" }
        $until = if ($Hours -gt 0) { $now.AddHours($Hours) } else { Get-BuildLockNextClock $now $cfg.night_end -After }
    } elseif ($State -eq 'off') {
        $n = 1
        $until = Get-BuildLockNextClock $now $cfg.night_end -After
    } else { throw "build_lock: -Night takes on or off, got '$State'" }
    New-Item -ItemType Directory -Force -Path $script:BuildLockRoot | Out-Null
    $rec = [ordered]@{ mode = $State; slots = $n; until_utc = $until.ToUniversalTime().ToString('o'); until_local = $until.ToString('yyyy-MM-dd HH:mm')
        set_local = $now.ToString('yyyy-MM-dd HH:mm'); set_utc = [DateTime]::UtcNow.ToString('o'); set_by_pid = $PID; worktree = (Get-Location).Path }
    $f = Join-Path $script:BuildLockRoot 'night.json'
    [IO.File]::WriteAllText("$f.tmp", ($rec | ConvertTo-Json -Compress))
    Move-Item -LiteralPath "$f.tmp" -Destination $f -Force
    Write-BuildLockHistory $script:BuildLockRoot ([ordered]@{ event = "night-$State"; kind = 'build'; pid = $PID; slots = $n; until_utc = $rec.until_utc; worktree = $rec.worktree })
    return [pscustomobject]$rec
}

# Quiet mode (build_lock.ps1 -Quiet on|off): quiet.json with its expiry, or no file. Get returns
# $null when it is off or expired. The full_speed.ps1 watcher reads the same file.
# How much longer every time limit is now: 3 in quiet mode (4 slow cores instead of 20 threads; a
# build that takes 25 min at full speed would reach its 55 min limit), else 1. Enter-BuildLock applies
# it to the hold limit when it gets the lock, prepush to its step limits.
$script:BuildLockQuietSlowFactor = 3
function Get-BuildLockSlowFactor { if (Get-BuildLockQuiet) { $script:BuildLockQuietSlowFactor } else { 1 } }
function Get-BuildLockQuiet {
    $r = Read-BuildLockFile (Join-Path $script:BuildLockRoot 'quiet.json')
    if (-not $r -or -not $r.until_utc) { return $null }
    try { $until = [DateTime]::Parse($r.until_utc, [Globalization.CultureInfo]::InvariantCulture, [Globalization.DateTimeStyles]::RoundtripKind).ToLocalTime() } catch { return $null }
    if ((Get-BuildLockNow) -ge $until) { return $null }
    return [pscustomobject]@{ Until = $until; Set = $r.set_local }
}

function Set-BuildLockQuiet([string]$State, [double]$Hours = 0) {
    $f = Join-Path $script:BuildLockRoot 'quiet.json'
    $until = $null
    if ($State -eq 'on') {
        $now = Get-BuildLockNow
        $until = $now.AddHours($(if ($Hours -gt 0) { $Hours } else { $script:BuildLockQuietHours }))
        New-Item -ItemType Directory -Force -Path $script:BuildLockRoot | Out-Null
        $rec = [ordered]@{ until_utc = $until.ToUniversalTime().ToString('o'); until_local = $until.ToString('yyyy-MM-dd HH:mm'); set_local = $now.ToString('yyyy-MM-dd HH:mm'); set_by_pid = $PID }
        [IO.File]::WriteAllText("$f.tmp", ($rec | ConvertTo-Json -Compress))
        Move-Item -LiteralPath "$f.tmp" -Destination $f -Force
        Start-FullSpeedWatcher -Always
    } else { $null = Remove-BuildLockFile $f }
    Write-BuildLockHistory $script:BuildLockRoot ([ordered]@{ event = "quiet-$State"; kind = 'build'; pid = $PID; until_utc = $(if ($until) { $until.ToUniversalTime().ToString('o') } else { $null }); worktree = (Get-Location).Path })
    return $until
}

# A process that builds outside the lock and must not overlap night slots (build_seed.ps1, a
# cold build of every dependency): while it lives the build lock has 1 slot. It takes no slot
# itself, as before. Exit-BuildLockSingle removes the record; a dead pid's record is ignored.
function Enter-BuildLockSingle([string]$Purpose) {
    $dir = Join-Path $script:BuildLockRoot 'single'
    New-Item -ItemType Directory -Force -Path $dir | Out-Null
    $f = Join-Path $dir "$PID.json"
    [IO.File]::WriteAllText($f, ([ordered]@{ pid = $PID; pid_start = Get-BuildLockProcessStart $PID; purpose = $Purpose; worktree = (Get-Location).Path; started_utc = [DateTime]::UtcNow.ToString('o') } | ConvertTo-Json -Compress))
    Write-Host "build_lock: build slots held at 1 while $Purpose runs (pid $PID)"
    return $f
}
function Exit-BuildLockSingle([string]$File) { if ($File) { $null = Remove-BuildLockFile $File } }

<#
Whether the build-lock waiter at $Pos of $Queue may take a slot now. Returns Admit, Slots (the
slot numbers to try, in order), Reason (for the wait line) and Headroom/Need (GiB, when the memory
guard ran). Rules (docs/TOOLCHAIN.md "Build lock"):
- an all-slots request ahead (-AllSlots, -Exclusive, build_gate perf) blocks every waiter behind it;
- an all-slots request needs position 1 and every slot file free, and takes all of them;
- otherwise the waiter needs held + $Pos < slot count (FIFO: each waiter ahead may take one);
- a waiter that would not be the only holder (held + $Pos >= 1) needs commit headroom >=
  min_headroom_gib x (1 + holders younger than ramp_minutes + $Pos): the builds that have not yet
  reached their peak get their share. The first holder is never memory-gated.
- exception (F1244 follow-up, 2026-12-10): an old-version waiter (a copy of this script from
  before the build slots, Codex in another checkout) can only ever take slot 1 (`lock`). A waiter
  may pass old-version waiters ahead of it, never a new-version one, into slots 2..N only: it
  needs held slots 2..N + new-version waiters ahead < N - 1. The old waiter keeps its claim on
  slot 1; the memory guard still counts every waiter ahead. Without this one old waiter at the
  front kept slot 2 empty all night.
Read the queue before calling this: a waiter that acquires writes its slot record before it
deletes its queue entry, so it is always counted once (or twice, which only delays).
#>
# The git checkout that contains $Path: the nearest folder upward with a `.git` folder or file
# (a worktree has a file). $null outside a checkout (the self-test's lock root).
function Get-BuildLockCheckout([string]$Path) {
    # DirectoryInfo, not Split-Path: Split-Path -Parent of a drive ("C:") is an error, which is
    # terminating under ErrorActionPreference Stop. Parent of a drive root is $null.
    if (-not $Path) { return $null }
    try {
        $d = [IO.DirectoryInfo]::new([IO.Path]::GetFullPath($Path))
        while ($d) {
            if ([IO.Directory]::Exists((Join-Path $d.FullName '.git')) -or [IO.File]::Exists((Join-Path $d.FullName '.git'))) { return $d.FullName.TrimEnd('\') }
            $d = $d.Parent
        }
    } catch {}
    return $null
}

# Build-lock queue entries of other waiters from checkout $Checkout (the one-entry-per-checkout
# cap). Entries of older copies of this script carry no `checkout`; their worktree decides.
function Get-BuildLockCheckoutEntries($Queue, [string]$Checkout, [string]$OwnEntry) {
    $out = @()
    if (-not $Checkout) { return $out }
    foreach ($q in @($Queue)) {
        if ($q.File -eq $OwnEntry) { continue }
        $c = if ($q.Record.checkout) { "$($q.Record.checkout)" } else { Get-BuildLockCheckout "$($q.Record.worktree)" }
        if ($c -and $c -ieq $Checkout) { $out += $q }
    }
    return $out
}

# The gate of $Checkout that an ordinary build there would disturb, or $null: its push_main holds
# the push lock, or its gate or precheck tests hold the gpu or wait for it. A build in between
# replaces the test programs, so the gate would test other code or compile again under the gpu lock.
function Get-BuildLockOwnGate([string]$Checkout) {
    if (-not $Checkout) { return $null }
    $c = @(Get-BuildLockHolders 'push') + @(@(Get-BuildLockHolders 'gpu') + @(Get-BuildLockQueue 'gpu') | Where-Object { $_.Record.gate_tests })
    return @(Get-BuildLockCheckoutEntries $c $Checkout '') | Select-Object -First 1
}

# A queue record written by a copy of build_lock.ps1 from before the build slots (F1244): it has
# neither lock_format nor all_slots. Such a waiter only ever takes slot 1. An unreadable record
# counts as new (it may be one being written).
function Test-BuildLockOldClient($Record) {
    if (-not $Record) { return $false }
    $names = @($Record.PSObject.Properties | ForEach-Object { $_.Name })
    return -not ($names -contains 'lock_format' -or $names -contains 'all_slots')
}

function Get-BuildLockAdmission($Queue, [int]$Pos, [switch]$AllSlots) {
    $sl = Get-BuildLockSlots
    $holders = @(Get-BuildLockHolders 'build')
    $held = @($holders | ForEach-Object { $_.Slot } | Sort-Object -Unique).Count
    $res = [pscustomobject]@{ Admit = $false; Slots = @(); Reason = ''; Headroom = $null; Need = $null; Mode = $sl.Mode; SlotCount = $sl.Slots; Held = $held; PassedOld = 0 }
    for ($i = 0; $i -lt $Pos; $i++) {
        if ($Queue[$i].Record.all_slots) { $res.Reason = "behind an all-slots request (pid $($Queue[$i].Record.pid))"; return $res }
    }
    if ($AllSlots) {
        if ($Pos -ne 0) { $res.Reason = 'all-slots request waits for its turn'; return $res }
        if ($held -gt 0) { $res.Reason = "all-slots request waits for $held held slot(s) to free"; return $res }
        $res.Admit = $true; $res.Slots = @(1..$script:BuildLockMaxSlots); return $res
    }
    $upperOnly = $false
    if ($held + $Pos -ge $sl.Slots) {
        # Pass old-version waiters ahead (they only take slot 1), into slots 2..N only.
        $old = 0
        for ($i = 0; $i -lt $Pos; $i++) { if (Test-BuildLockOldClient $Queue[$i].Record) { $old++ } }
        $heldHi = @($holders | Where-Object { $_.Slot -ge 2 } | ForEach-Object { $_.Slot } | Sort-Object -Unique).Count
        if ($Pos -gt 0 -and $old -gt 0 -and $heldHi + ($Pos - $old) -lt $sl.Slots - 1) { $upperOnly = $true; $res.PassedOld = $old }
        else { $res.Reason = "$($sl.Mode): $held of $($sl.Slots) slot(s) held"; return $res }
    }
    if ($held + $Pos -ge 1) {
        $cfg = $sl.Config
        $young = @($holders | Where-Object { $s = Get-BuildLockSecondsSince $_.Record.started_utc; $null -eq $s -or $s -lt $cfg.ramp_minutes * 60 } | ForEach-Object { "$($_.Record.pid)" } | Sort-Object -Unique).Count
        $need = $cfg.min_headroom_gib * (1 + $young + $Pos)
        $hr = (Get-BuildLockCommit).Headroom / 1GB
        $res.Headroom = [Math]::Round($hr, 1); $res.Need = $need
        if ($hr -lt $need) { $res.Reason = ("{0}: slot free, but commit headroom {1:N1} GiB < {2:N0} GiB (memory guard)" -f $sl.Mode, $hr, $need); return $res }
    }
    $res.Admit = $true
    $res.Slots = if ($upperOnly) { @(2..$sl.Slots) } else { @(1..$sl.Slots) }
    return $res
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
                if ((Remove-BuildLockFile $f.FullName) -and $r -and $r.pid) {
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
# Processes of interest outside every build-lock holder's tree: $HolderPid and the pids of all
# live build slot holders count as inside.
function Get-BuildLockOutsideProcesses([int]$HolderPid) {
    $inside = @(@($HolderPid) + @(Get-BuildLockHolders 'build' | ForEach-Object { [int]$_.Record.pid }) | Where-Object { $_ } | Sort-Object -Unique)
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
        for ($i = 0; $i -lt 64 -and $id -and $inside.Count; $i++) {
            if ($inside -contains $id) { $mine = $true; break }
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
    foreach ($h in @(Get-BuildLockHolders $Kind)) { if ("$($h.Record.pid)" -eq $held) { return $true } }
    return $false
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
    foreach ($h in @(Get-BuildLockHolders 'build')) {
        $holder = $h.Record
        if ($holder.started_utc -and "$($holder.pid)" -ne "$ExceptPid") {
            try { $intervals += , @([DateTime]::Parse($holder.started_utc).ToUniversalTime(), [DateTime]::UtcNow) } catch {}
        }
    }
    # Union of the clipped intervals: holds of several build slots overlap each other.
    $clipped = @()
    foreach ($iv in $intervals) {
        $a = if ($iv[0] -gt $FromUtc) { $iv[0] } else { $FromUtc }
        $b = if ($iv[1] -lt $ToUtc) { $iv[1] } else { $ToUtc }
        if ($b -gt $a) { $clipped += , @($a, $b) }
    }
    $sum = 0.0; $curA = $null; $curB = $null
    foreach ($iv in @($clipped | Sort-Object { $_[0] })) {
        if ($null -eq $curA) { $curA = $iv[0]; $curB = $iv[1]; continue }
        if ($iv[0] -le $curB) { if ($iv[1] -gt $curB) { $curB = $iv[1] } }
        else { $sum += ($curB - $curA).TotalSeconds; $curA = $iv[0]; $curB = $iv[1] }
    }
    if ($null -ne $curA) { $sum += ($curB - $curA).TotalSeconds }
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

# One watcher per machine opts DRIG's build and test processes out of Windows' background power
# throttling (tools\full_speed.ps1 has the reason), or in quiet mode into it. A lock request starts it, and the watchdog of
# a hold starts it again if it ended meanwhile. Its working directory is not this checkout, which
# would then not be removable. Off under a test lock root and, without -Always, with GRID_FULL_SPEED=0.
function Start-FullSpeedWatcher([switch]$Always) {
    if ($env:GRID_BUILD_LOCK_ROOT -or ($env:GRID_FULL_SPEED -eq '0' -and -not $Always)) { return }
    try {
        $m = $null
        if ([Threading.Mutex]::TryOpenExisting('Global\drig-full-speed', [ref]$m)) { $m.Dispose(); return }
        $watcher = Join-Path $PSScriptRoot 'full_speed.ps1'
        if (-not (Test-Path -LiteralPath $watcher)) { return }
        Start-Process -FilePath $script:BuildLockPowerShell -WindowStyle Hidden -WorkingDirectory $env:SystemRoot -ArgumentList @(
            '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "`"$watcher`"") | Out-Null
    } catch {}
}

# ---- gpu reservations of push gates ------------------------------------------------------------
# A push gate compiles for minutes under the build lock and then needs the gpu, while main waits
# for it. On 22 December 2026 a 45-minute measurement took the free gpu during the compile and the
# gate, with the push lock in hand, waited 41 minutes. So the gate leaves `reserve\<pid>.json` in
# the gpu root while it compiles, and a long run that has not started lets it go first:
# - only a run without -Priority that is exclusive or has a hold limit above $BuildLockYieldMinutes
#   yields (its queue record says yields), and not one that already holds build slots;
# - at the head of the queue it yields to one gate (yielded_to) and then takes its turn, so a row
#   of pushes cannot keep it waiting; short runs behind it pass meanwhile;
# - a reservation ends with its process, with the gate's gpu lock or at its own time limit.
# Quiet mode uses the same way: it counts as a reservation that never lets such a run (or any
# -Gpu -Exclusive one) go first, however often it yielded, until quiet mode ends.
$script:BuildLockYieldMinutes = 10
$script:BuildLockQuietHours = 6
function New-BuildLockGpuReservation([string]$Purpose, [double]$Minutes = 60) {
    $dir = Join-Path (Get-BuildLockRoot 'gpu') 'reserve'
    New-Item -ItemType Directory -Force -Path $dir | Out-Null
    $now = (Get-Date).ToUniversalTime()
    $r = [ordered]@{ id = "reserve-$PID-$($now.Ticks)"; pid = $PID; pid_start = Get-BuildLockProcessStart $PID; purpose = $Purpose
        worktree = (Get-Location).Path; created_utc = $now.ToString('o'); expires_utc = $now.AddMinutes($Minutes).ToString('o') }
    $file = Join-Path $dir "$PID.json"
    Write-BuildLockEntry $file ($r | ConvertTo-Json -Compress)
    return $file
}
function Remove-BuildLockGpuReservation([string]$File) { if ($File) { $null = Remove-BuildLockFile $File } }

# The live reservations, oldest first, before them quiet mode (id quiet, pid 0) when it is on.
# Those of dead processes and expired ones are deleted.
function Get-BuildLockGpuReservations {
    $dir = Join-Path (Get-BuildLockRoot 'gpu') 'reserve'
    $live = @()
    $quiet = Get-BuildLockQuiet
    if ($quiet) { $live += [pscustomobject]@{ id = 'quiet'; pid = 0; purpose = "quiet mode until $($quiet.Until.ToString('HH:mm'))"; created_utc = '' } }
    if (-not (Test-Path -LiteralPath $dir)) { return $live }
    foreach ($f in @(Get-ChildItem -LiteralPath $dir -Filter '*.json' -File)) {
        $r = Read-BuildLockFile $f.FullName
        if (-not $r) { continue }
        $left = $null
        try { $left = ([DateTime]::Parse($r.expires_utc).ToUniversalTime() - [DateTime]::UtcNow).TotalSeconds } catch {}
        if ($null -eq $left -or $left -le 0 -or (Test-BuildLockRecordDead $r)) { $null = Remove-BuildLockFile $f.FullName; continue }
        $live += $r
    }
    return @($live | Sort-Object created_utc)
}

function Format-BuildLockGpuYield($Reservation) {
    if ($Reservation.id -eq 'quiet') { return 'quiet mode is on (build_lock.ps1 -Quiet off ends it)' }
    return "the push gate pid $($Reservation.pid) will need the gpu and goes first"
}

# The reservation the gpu waiter with this record lets go first, or $null.
function Get-BuildLockGpuYield($Record, $Reservations) {
    if (-not $Record -or -not $Record.yields) { return $null }
    foreach ($r in @($Reservations)) {
        if (-not $r -or "$($r.pid)" -eq "$($Record.pid)") { continue }
        if ($r.id -eq 'quiet') { return $r }
        if (-not $Record.yielded_to -or $Record.yielded_to -eq $r.id) { return $r }
    }
    return $null
}

# Why the exclusive request whose gpu queue entry is $GpuEntry must not wait for build slots now, or
# $null when it may: it is first in the gpu queue and nobody holds the gpu. Text is for the wait
# line. Behind is the entry of a waiter behind it that keeps a build slot while it waits for the gpu
# (an older copy of this script, or a run nested in a build hold): the request must go behind it,
# or each would wait for what the other has. With -Draining (it waits for the build slots already) a
# short run that passed it is no obstacle for its first 10 minutes.
function Get-BuildLockGpuObstacle([string]$GpuEntry, [switch]$Draining) {
    $res = @(Get-BuildLockGpuReservations)
    $q = @(Get-BuildLockQueue 'gpu')
    $own = @($q | Where-Object { $_.File -eq $GpuEntry }) | Select-Object -First 1
    $gate = if ($own) { Get-BuildLockGpuYield $own.Record $res } else { $null }
    if ($gate) { return [pscustomobject]@{ Text = (Format-BuildLockGpuYield $gate); Behind = $null } }
    $q = @($q | Where-Object { $_.File -eq $GpuEntry -or -not (Get-BuildLockGpuYield $_.Record $res) })
    $at = -1
    for ($i = 0; $i -lt $q.Count; $i++) { if ($q[$i].File -eq $GpuEntry) { $at = $i; break } }
    if ($at -ne 0) { return [pscustomobject]@{ Text = "no longer first in the gpu queue"; Behind = $null } }
    $h = @(Get-BuildLockHolders 'gpu')
    $passing = $Draining -and $h.Count -and $h[0].Record.short -and (Get-BuildLockSecondsSince $h[0].Record.started_utc) -lt 60 * $script:BuildLockYieldMinutes
    if ($h.Count -and -not $passing) { return [pscustomobject]@{ Text = "the gpu is held by $(Format-BuildLockHolder $h[0].Record)"; Behind = $null } }
    $behind = @($q | Select-Object -Skip 1 | Where-Object { $_.Record.pid })
    if (-not $behind.Count) { return $null }
    $holders = @(Get-BuildLockHolders 'build' | ForEach-Object { [int]$_.Record.pid } | Sort-Object -Unique)
    if (-not $holders.Count) { return $null }
    # Who descends from whom does not change, so the process table is read once per set of pids.
    $key = "$($holders -join ',')|$(@($behind | ForEach-Object { $_.Record.pid }) -join ',')"
    if ($script:BuildLockObstacleKey -ne $key) {
        $script:BuildLockObstacleTree = @($holders) + @(Get-BuildLockDescendants $holders (Get-BuildLockProcessTable))
        $script:BuildLockObstacleKey = $key
    }
    $keeps = @($behind | Where-Object { $script:BuildLockObstacleTree -contains [int]$_.Record.pid }) | Select-Object -Last 1
    if ($keeps) { return [pscustomobject]@{ Text = "gpu waiter pid $($keeps.Record.pid) holds a build slot"; Behind = $keeps.File } }
    return $null
}

<#
Both locks for a measurement that needs a machine without compiles (-Gpu -Exclusive, build_gate's
perf phase): every build slot and the gpu. Returns the two handles, build first; release them in
reverse order. The request waits for its turn in the gpu queue first and holds nothing meanwhile.
Only when it is first there and the gpu is free does it ask for the build slots, and it takes the
gpu right after them. Taking the build lock first (before 22 December 2026) kept every build slot
idle for as long as another run used the gpu, and that wait counted against the hold limit.
#>
function Enter-BuildLockExclusive {
    param(
        [string]$Purpose = 'measurement',
        [double]$TimeoutMinutes = 0,
        [int]$ReportSeconds = 60,
        [double]$HoldMinutes = $script:BuildLockDefaultHoldMinutes,
        [int]$GraceSeconds = $script:BuildLockDefaultGraceSeconds,
        [switch]$Priority
    )
    $common = @{ Purpose = $Purpose; TimeoutMinutes = $TimeoutMinutes; ReportSeconds = $ReportSeconds; HoldMinutes = $HoldMinutes; GraceSeconds = $GraceSeconds; Priority = $Priority }
    if ((Test-BuildLockHeldByAncestor 'build') -or (Test-BuildLockHeldByAncestor 'gpu')) {
        # Nested in a hold: the plain order, which refuses a build lock under a gpu hold.
        $b = Enter-BuildLock @common -AllSlots
        try { $g = Enter-BuildLock @common -Kind gpu } catch { Exit-BuildLock $b; throw }
        return @($b, $g)
    }
    $g = Enter-BuildLock @common -Kind gpu -WithAllBuildSlots
    return @($g.BuildLock, $g)
}

function Enter-BuildLock {
    param(
        [string]$Purpose = 'build',
        [double]$TimeoutMinutes = 0,
        [int]$ReportSeconds = 60,
        [double]$HoldMinutes = $script:BuildLockDefaultHoldMinutes,
        [int]$GraceSeconds = $script:BuildLockDefaultGraceSeconds,
        [ValidateSet('build', 'gpu', 'push')][string]$Kind = 'build',
        [switch]$Priority,
        # Build lock only: wait until no build slot is held and take every slot (a measurement
        # that needs a machine without compiles: -Gpu -Exclusive, build_gate's perf phase).
        [switch]$AllSlots,
        # gpu: the tests of a push gate or precheck. They count as short whatever their limit is.
        [switch]$GateTests,
        # The next three belong to Enter-BuildLockExclusive. gpu: at the head of the queue, with the
        # gpu free, take every build slot before the gpu (the handle's BuildLock).
        [switch]$WithAllBuildSlots,
        # build: give up the wait (return $null) once the request with this gpu queue entry has to
        # wait for the gpu again (Get-BuildLockGpuObstacle).
        [string]$WhileGpuHead = '',
        # build: queue under this arrival time (UTC ticks) instead of now.
        [long]$QueueTicks = 0
    )
    if ($Kind -ne 'build') { $AllSlots = $false }
    if ($Kind -ne 'gpu') { $WithAllBuildSlots = $false }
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
    Start-FullSpeedWatcher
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
        checkout = Get-BuildLockCheckout (Get-Location).Path
        purpose = $Purpose
        queued_utc = (Get-Date).ToUniversalTime().ToString('o')
        started_utc = $null
        hold_minutes = $HoldMinutes
        deadline_utc = $null
        watchdog_pid = $null
        job = $null
        kind = $Kind
        priority = [bool]$Priority
        all_slots = [bool]$AllSlots
        # 2 = knows the build slots (Test-BuildLockOldClient); entries without it are old clients.
        lock_format = 2
        slot = $null
        # gpu: a long or exclusive run lets a push gate with a reservation go first, once.
        yields = ($Kind -eq 'gpu' -and -not $Priority -and ($WithAllBuildSlots -or $HoldMinutes -gt $script:BuildLockYieldMinutes) -and -not (Test-BuildLockHeldByAncestor 'build'))
        yielded_to = $null
        # gpu: a short run passes an exclusive one that is first but still waits for running builds
        # to end (draining).
        short = ($Kind -eq 'gpu' -and -not $WithAllBuildSlots -and ($GateTests -or $Priority -or $HoldMinutes -le $script:BuildLockYieldMinutes))
        draining = $false
        gate_tests = [bool]$GateTests
    }
    $mayYield = $me.yields
    $ticks = if ($QueueTicks -gt 0) { $QueueTicks } else { $rawTicks }
    if ($Priority) { $ticks -= $script:BuildLockPriorityOffset }
    $entry = Join-Path $queueDir ('{0:D19}-{1}.json' -f $ticks, $PID)
    # One queue entry per checkout: an ordinary build waiter queues only when no other entry of
    # its checkout is in the queue (push gates and all-slots requests are exempt).
    $capCheckout = if ($Kind -eq 'build' -and -not $Priority -and -not $AllSlots) { $me.checkout } else { $null }
    $gateCheckout = if ($capCheckout -and -not (Test-BuildLockHeldByAncestor 'push')) { $capCheckout } else { $null }
    $began = Get-Date
    $lastLine = ''; $lastReport = [DateTime]::MinValue
    $queued = $false
    $buildHandle = $null
    try {
        while ($true) {
            while ($capCheckout) {
                $twins = @(Get-BuildLockCheckoutEntries @(Get-BuildLockQueue $Kind) $capCheckout $entry)
                if (-not $twins.Count) { break }
                $t = $twins[0].Record
                $line = "${label}: waiting for $Purpose outside the queue: this checkout already has a queued build (pid $($t.pid) [$($t.purpose)]); one queue entry per checkout, so batch changes into one build"
                if ($line -ne $lastLine -or ((Get-Date) - $lastReport).TotalSeconds -ge $ReportSeconds) {
                    Write-Host $line; $lastLine = $line; $lastReport = Get-Date
                }
                if ($TimeoutMinutes -gt 0 -and ((Get-Date) - $began).TotalMinutes -ge $TimeoutMinutes) {
                    throw "${label}: gave up after $TimeoutMinutes min waiting for $Purpose"
                }
                Start-Sleep -Seconds 3
            }
            Write-BuildLockEntry $entry ($me | ConvertTo-Json -Compress)
            if (-not $queued) { Write-BuildLockHistory $root (Get-BuildLockHistoryBase $me 'queued'); $queued = $true }
            if (-not $capCheckout) { break }
            # Two waiters of one checkout that queued at the same moment: the later entry steps out.
            $earlier = @(Get-BuildLockCheckoutEntries @(Get-BuildLockQueue $Kind) $capCheckout $entry | Where-Object { [string]::CompareOrdinal((Split-Path -Leaf $_.File), (Split-Path -Leaf $entry)) -lt 0 })
            if (-not $earlier.Count) { break }
            $null = Remove-BuildLockFile $entry
        }
        while ($true) {
            $own = if ($gateCheckout) { Get-BuildLockOwnGate $gateCheckout } else { $null }
            if ($own) {
                # Out of the queue meanwhile, so nobody waits behind it; back under the old name later.
                $null = Remove-BuildLockFile $entry
                while ($own) {
                    $line = "${label}: waiting for $Purpose outside the queue: a gate of this checkout is running (pid $($own.Record.pid) [$($own.Record.purpose)]); a build now would replace its test programs"
                    if ($line -ne $lastLine -or ((Get-Date) - $lastReport).TotalSeconds -ge $ReportSeconds) { Write-Host $line; $lastLine = $line; $lastReport = Get-Date }
                    if ($TimeoutMinutes -gt 0 -and ((Get-Date) - $began).TotalMinutes -ge $TimeoutMinutes) { throw "${label}: gave up after $TimeoutMinutes min waiting for $Purpose" }
                    Start-Sleep -Seconds 3
                    $own = Get-BuildLockOwnGate $gateCheckout
                }
                Write-BuildLockEntry $entry ($me | ConvertTo-Json -Compress)
            }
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
            # Which slot files to try now. The gpu and push locks: only `lock`, at the queue head.
            # The build lock (Get-BuildLockAdmission): the head tries slots 1..S in order; a
            # later waiter tries S..2, so it never takes `lock` from an older copy of this
            # script waiting at the head for it (that copy knows no other slot).
            $tryFiles = @(); $adm = $null; $gate = $null
            if ($Kind -eq 'gpu') {
                # Long runs that let a push gate pass do not count as ahead of anyone.
                $res = @(Get-BuildLockGpuReservations)
                $gate = Get-BuildLockGpuYield $me $res
                if ($gate -and $gate.id -ne 'quiet' -and $pos -eq 0 -and -not $me.yielded_to) {
                    Write-Host "${label}: $Purpose lets the push gate pid $($gate.pid) [$($gate.purpose)] use the gpu first"
                    $me.yielded_to = $gate.id
                    Write-BuildLockEntry $entry ($me | ConvertTo-Json -Compress)
                }
                $queue = @($queue | Where-Object { $_.File -eq $entry -or -not (Get-BuildLockGpuYield $_.Record $res) })
                # An exclusive run at the head that waits for builds to end: short runs pass it and
                # the long ones queued behind it, in their own order.
                if ($me.short -and $queue[0].Record.draining) { $queue = @($queue | Where-Object { $_.File -eq $entry -or $_.Record.short }) }
                for ($i = 0; $i -lt $queue.Count; $i++) { if ($queue[$i].File -eq $entry) { $pos = $i; break } }
            }
            if ($WhileGpuHead) {
                $ob = Get-BuildLockGpuObstacle $WhileGpuHead -Draining
                if ($ob) {
                    Write-Host "${label}: $Purpose stops waiting for the build slots: $($ob.Text)"
                    $null = Remove-BuildLockFile $entry
                    $ev = Get-BuildLockHistoryBase $me 'left-queue'
                    $ev.wait_s = [int]((Get-Date) - $began).TotalSeconds; $ev.outcome = 'left-queue'; $ev.note = $ob.Text
                    Write-BuildLockHistory $root $ev
                    return $null
                }
            }
            if ($WithAllBuildSlots -and $pos -eq 0 -and -not $buildHandle -and -not $gate) {
                $ob = Get-BuildLockGpuObstacle $entry
                if ($ob -and $ob.Behind) {
                    # Go right behind that waiter: write the new entry first, so our place is never empty.
                    $t = [long]((Split-Path -Leaf $ob.Behind) -split '-')[0] + 1
                    $moved = Join-Path $queueDir ('{0:D19}-{1}.json' -f $t, $PID)
                    Write-Host "${label}: $Purpose lets a waiter pass: $($ob.Text)"
                    Write-BuildLockEntry $moved ($me | ConvertTo-Json -Compress)
                    $null = Remove-BuildLockFile $entry
                    $entry = $moved
                    continue
                }
                if (-not $ob) {
                    $left = 0.0
                    if ($TimeoutMinutes -gt 0) { $left = [Math]::Max(0.05, $TimeoutMinutes - ((Get-Date) - $began).TotalMinutes) }
                    $me.draining = $true
                    Write-BuildLockEntry $entry ($me | ConvertTo-Json -Compress)
                    $buildHandle = Enter-BuildLock -Purpose $Purpose -TimeoutMinutes $left -ReportSeconds $ReportSeconds -HoldMinutes $HoldMinutes -GraceSeconds $GraceSeconds -Priority:$Priority -AllSlots -WhileGpuHead $entry -QueueTicks $rawTicks
                    # The queue may have changed during that wait: look again, now with the slots.
                    $me.draining = $false
                    # With the slots in hand it no longer yields: nobody could compile meanwhile.
                    if ($buildHandle) { $me.yields = $false }
                    Write-BuildLockEntry $entry ($me | ConvertTo-Json -Compress)
                    if ($buildHandle) { continue }
                }
            }
            if ($Kind -ne 'build') {
                if ($pos -eq 0 -and -not $gate -and (-not $WithAllBuildSlots -or $buildHandle)) { $tryFiles = @($lockPath) }
            } else {
                $adm = Get-BuildLockAdmission $queue $pos -AllSlots:$AllSlots
                if ($adm.Admit) {
                    $order = if ($AllSlots -or $pos -eq 0) { @($adm.Slots) } else { @($adm.Slots | Where-Object { $_ -ge 2 } | Sort-Object -Descending) }
                    $tryFiles = @($order | ForEach-Object { Get-BuildLockSlotFile $root $_ })
                }
            }
            $fs = $null; $extraStreams = @(); $slotFile = $null
            foreach ($tf in $tryFiles) {
                $stale = Read-BuildLockFile $tf
                $s1 = $null
                try { $s1 = [IO.File]::Open($tf, 'OpenOrCreate', 'ReadWrite', 'Read') } catch { $s1 = $null }
                if (-not $s1) {
                    if ($AllSlots) { break }
                    continue
                }
                if ($stale -and $stale.pid -and $stale.pid -ne $PID) {
                    Write-Host "${label}: previous holder pid $($stale.pid) [$($stale.purpose)] of $(Split-Path -Leaf $tf) is gone; taking over its stale lock"
                    $ev = Get-BuildLockHistoryBase $stale 'dead-holder-cleared'
                    $ev.kind = $Kind; $ev.outcome = 'dead-holder-cleared'; $ev.hold_s = Get-BuildLockSecondsSince $stale.started_utc
                    $ev.started_utc = $stale.started_utc; $ev.cleared_by = $PID; $ev.file = (Split-Path -Leaf $tf)
                    Write-BuildLockHistory $root $ev
                }
                if (-not $fs) { $fs = $s1; $slotFile = $tf } else { $extraStreams += $s1 }
                if (-not $AllSlots) { break }
            }
            if ($AllSlots -and $fs -and ($extraStreams.Count + 1) -lt $tryFiles.Count) {
                # Not every slot was free after all (a racing waiter): give back what was opened.
                foreach ($x in @(@($fs) + $extraStreams)) { try { $x.Close() } catch {} }
                $fs = $null; $extraStreams = @()
            }
            if ($fs) {
                    $slotNo = if ($slotFile -match '\.(\d)$') { [int]$Matches[1] } else { 1 }
                    $me.slot = $slotNo
                    if ($adm) {
                        $me.slots_mode = "$($adm.Mode) $($adm.SlotCount)"
                        if ($null -ne $adm.Headroom) { $me.headroom_gib = $adm.Headroom }
                    }
                    $acquired = Get-Date
                    $me.started_utc = $acquired.ToUniversalTime().ToString('o')
                    # Quiet mode runs on the few efficiency cores: every limit is longer there.
                    $HoldMinutes = $HoldMinutes * (Get-BuildLockSlowFactor)
                    $me.hold_minutes = $HoldMinutes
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
                            id = $me.id; priority = [bool]$Priority; queued_utc = $me.queued_utc; lock_file = (Split-Path -Leaf $slotFile) }
                        $b64 = [Convert]::ToBase64String([Text.Encoding]::UTF8.GetBytes(($spec | ConvertTo-Json -Compress)))
                        $watch = Start-Process -FilePath $script:BuildLockPowerShell -WindowStyle Hidden -PassThru -ArgumentList @(
                            '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "`"$script:BuildLockScript`"", '-Watchdog', $b64)
                    } catch { Write-Host "${label}: WARNING could not start the watchdog: $($_.Exception.Message)" }
                    # Before this process joins the job: the cap run must not be a member (killed with it).
                    Start-BuildDirCap
                    Start-FullSpeedWatcher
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
                    foreach ($w in @(@($fs) + $extraStreams)) { $w.SetLength(0); $w.Write($bytes, 0, $bytes.Length); $w.Flush() }
                    $null = Remove-BuildLockFile $entry
                    $waited = [int]($acquired - $began).TotalSeconds
                    $outside = Format-BuildLockOutsiders (Get-BuildLockOutsideProcesses $PID)
                    $note = if ($outside) { "; outside the lock: $outside" } else { '' }
                    $prio = if ($Priority) { ' (priority)' } else { '' }
                    $slotNote = ''
                    if ($Kind -eq 'build') { $slotNote = if ($AllSlots) { ', all build slots' } elseif ($adm) { ", slot $slotNo of $($adm.SlotCount) ($($adm.Mode))$(if ($adm.PassedOld) { ", past $($adm.PassedOld) old-version waiter(s) that can only take slot 1" })" } else { '' } }
                    Write-Host "${label}: acquired for $Purpose$prio after $waited s, limit $HoldMinutes min$slotNote$note"
                    [Environment]::SetEnvironmentVariable($envName, "$PID", 'Process')
                    $ev = Get-BuildLockHistoryBase $me 'acquired'
                    $ev.wait_s = $waited; $ev.started_utc = $me.started_utc; $ev.deadline_utc = $me.deadline_utc
                    if ($Kind -eq 'build') { $ev.slot = $slotNo; $ev.all_slots = [bool]$AllSlots; if ($adm) { $ev.slots = $adm.SlotCount; $ev.mode = $adm.Mode; $ev.headroom_gib = $adm.Headroom } }
                    Write-BuildLockHistory $root $ev
                    return [pscustomobject]@{ Record = $me; Stream = $fs; Nested = $false; Purpose = $Purpose; Acquired = $acquired; Deadline = $deadline
                        HoldMinutes = $HoldMinutes; WatchdogPid = $watchPid; WatchdogStart = $(if ($watch) { Get-BuildLockProcessStart $watch.Id } else { $null })
                        Job = $(if ($joined) { $job } else { [IntPtr]::Zero }); Kind = $Kind; Root = $root; EnvName = $envName; Waited = $waited; BuildOverlapSeconds = $null
                        ExtraStreams = $extraStreams; Slot = $slotNo; AllSlots = [bool]$AllSlots; BuildLock = $buildHandle }
            }
            if ($buildHandle) {
                # Somebody took the gpu in between: the slots go back until it is our turn again.
                Write-Host "${label}: another run took the gpu first; giving the build slots back"
                Exit-BuildLock $buildHandle
                $buildHandle = $null
                $me.yields = $mayYield
                Write-BuildLockEntry $entry ($me | ConvertTo-Json -Compress)
            }
            if ($Kind -eq 'build') {
                $hs = @(Get-BuildLockHolders 'build')
                $who = if ($hs.Count) { (@($hs | Group-Object { "$($_.Record.pid)" } | ForEach-Object { "slot $(@($_.Group | ForEach-Object { $_.Slot }) -join '+') " + (Format-BuildLockHolder $_.Group[0].Record) }) -join '; ') } else { 'nobody (a holder is starting)' }
                $why = if ($adm -and $adm.Reason) { "$($adm.Reason); " } else { '' }
                $line = "${label}: waiting for $Purpose, queue position $($pos + 1) of $($queue.Count); ${why}held by $who"
            } else {
                $holder = Read-BuildLockFile $lockPath
                $line = "${label}: waiting for $Purpose, queue position $($pos + 1) of $($queue.Count); lock held by $(Format-BuildLockHolder $holder)"
                if ($gate) { $line += "; $(Format-BuildLockGpuYield $gate)" }
                if ($WithAllBuildSlots) { $line += '; build slots stay free meanwhile' }
            }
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
        $null = Remove-BuildLockFile $entry
        if ($buildHandle) { Exit-BuildLock $buildHandle }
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
    foreach ($x in @($Lock.ExtraStreams)) { if ($x) { try { $x.SetLength(0) } catch {}; try { $x.Close() } catch {} } }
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
        $nSlots = if ($kind -eq 'build') { $script:BuildLockMaxSlots } else { 1 }
        $sl = $null
        if ($kind -eq 'build') {
            # Mode line: day / quiet / night-auto / night-manual, slot count, until when, memory guard.
            $sl = Get-BuildLockSlots
            $until = if ($sl.Until) { " until $($sl.Until.ToString('yyyy-MM-dd HH:mm'))" } else { '' }
            $mem = ''
            try { $c = Get-BuildLockCommit; $mem = ("; commit headroom {0:N1} GiB, memory guard {1:N0} GiB per extra build" -f ($c.Headroom / 1GB), $sl.Config.min_headroom_gib) } catch {}
            Write-Output ("build_lock: mode {0}, {1} slot(s){2} ({3}){4}" -f $sl.Mode, $sl.Slots, $until, $sl.Note, $mem)
        }
        $heldPids = @(); $heldSlots = 0; $primary = $null
        for ($slot = 1; $slot -le $nSlots; $slot++) {
            $lockPath = Get-BuildLockSlotFile $root $slot
            if (-not (Test-Path -LiteralPath $lockPath)) { continue }
            $free = $true
            try { $fs = [IO.File]::Open($lockPath, 'Open', 'ReadWrite', 'Read'); $fs.Close() } catch { $free = $false }
            if ($free) { continue }
            $heldSlots++
            $holder = Read-BuildLockFile $lockPath
            if ($holder -and "$($holder.pid)" -in $heldPids) { continue }  # an all-slots holder: listed once
            if ($holder) { $heldPids += "$($holder.pid)" }
            if (-not $primary) { $primary = $holder }
            $slotText = ''
            if ($kind -eq 'build') { $slotText = if ($holder -and $holder.all_slots) { ' [all slots]' } else { " [slot $slot]" } }
            Write-Output "${label}: held by $(Format-BuildLockHolder $holder)$slotText"
            if ($holder -and $holder.deadline_utc) {
                $over = ((Get-Date).ToUniversalTime() - [DateTime]::Parse($holder.deadline_utc).ToUniversalTime()).TotalMinutes
                if ($over -gt 0) {
                    $wd = if ($holder.watchdog_pid -and (Get-BuildLockProcessStart ([int]$holder.watchdog_pid))) { "watchdog pid $($holder.watchdog_pid) running" } else { 'no watchdog running' }
                    Write-Output ("${label}: OVER LIMIT by {0:N1} min ({1})" -f $over, $wd)
                }
            } elseif ($holder) { Write-Output "${label}: holder records no limit (an older build_lock.ps1)" }
        }
        if ($heldSlots -eq 0) { Write-Output "${label}: free" }
        elseif ($sl -and $heldSlots -lt $sl.Slots) { Write-Output ("${label}: {0} of {1} slot(s) free" -f ($sl.Slots - $heldSlots), $sl.Slots) }
        if ($kind -eq 'gpu') {
            foreach ($r in @(Get-BuildLockGpuReservations)) { if ($r.id -eq 'quiet') { Write-Output 'gpu_lock: quiet mode, no long or exclusive run starts'; continue }; Write-Output "gpu_lock: reserved by the push gate pid $($r.pid) [$($r.purpose)] in $($r.worktree) since $($r.created_utc)" }
        }
        $holder = $primary; $free = ($heldSlots -eq 0)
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
    $lockPath = Join-Path $s.root $(if ($s.lock_file) { "$($s.lock_file)" } else { 'lock' })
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
        Start-FullSpeedWatcher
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
    if ($rest.Count -ge 2 -and $rest[0] -eq '-Night') {
        # -Night on [-Hours N] [-Slots N] | -Night off (no command).
        $state = "$($rest[1])".ToLowerInvariant(); $nh = 0.0; $ns = 0; $more = @($rest | Select-Object -Skip 2)
        while ($more.Count -ge 2 -and $more[0] -in @('-Hours', '-Slots')) {
            $v = 0.0
            if (-not [double]::TryParse("$($more[1])", [Globalization.NumberStyles]::Float, [Globalization.CultureInfo]::InvariantCulture, [ref]$v) -or $v -le 0) { Write-Error "build_lock: $($more[0]) needs a positive number, got '$($more[1])'"; exit 2 }
            if ($more[0] -eq '-Hours') { $nh = $v } else { $ns = [int]$v }
            $more = @($more | Select-Object -Skip 2)
        }
        if ($more.Count -or $state -notin @('on', 'off') -or ($state -eq 'off' -and ($nh -or $ns))) { Write-Error 'usage: build_lock.ps1 -Night on [-Hours N] [-Slots N] | -Night off'; exit 2 }
        try { $r = Set-BuildLockNight $state $nh $ns } catch { Write-Error "$_"; exit 2 }
        if ($state -eq 'on') { Write-Output "build_lock: night mode on, $($r.slots) build slot(s) until $($r.until_local) (memory guard applies to slots 2-3)" }
        else { Write-Output "build_lock: night mode off, 1 build slot; the automatic night window stays off until $($r.until_local). Holders already running keep their slots." }
        $sl = Get-BuildLockSlots
        Write-Output ("build_lock: mode {0}, {1} slot(s)" -f $sl.Mode, $sl.Slots)
        exit 0
    }
    if ($rest.Count -ge 1 -and $rest[0] -eq '-Quiet') {
        # -Quiet on [-Hours N] | -Quiet off (no command).
        $state = "$($rest[1])".ToLowerInvariant(); $qh = 0.0
        $okArgs = ($state -eq 'off' -and $rest.Count -eq 2) -or ($state -eq 'on' -and $rest.Count -eq 2) -or ($state -eq 'on' -and $rest.Count -eq 4 -and $rest[2] -eq '-Hours' -and
            [double]::TryParse("$($rest[3])", [Globalization.NumberStyles]::Float, [Globalization.CultureInfo]::InvariantCulture, [ref]$qh) -and $qh -gt 0)
        if (-not $okArgs) { Write-Error 'usage: build_lock.ps1 -Quiet on [-Hours N] | -Quiet off'; exit 2 }
        $until = Set-BuildLockQuiet $state $qh
        if ($state -eq 'on') {
            Write-Output "build_lock: quiet mode on until $($until.ToString('yyyy-MM-dd HH:mm')): builds and tests on the efficiency cores, 1 build at a time, no new long gpu run"
            foreach ($h in @(Get-BuildLockHolders 'gpu')) { Write-Output "build_lock: the gpu is still used by $(Format-BuildLockHolder $h.Record)" }
        } else { $sl = Get-BuildLockSlots; Write-Output ("build_lock: quiet mode off; mode {0}, {1} slot(s)" -f $sl.Mode, $sl.Slots) }
        exit 0
    }
    $hold = $script:BuildLockDefaultHoldMinutes
    $grace = $script:BuildLockDefaultGraceSeconds
    $gpu = $false; $exclusive = $false; $priority = $false; $allSlots = $false
    while ($rest.Count -ge 1) {
        if ($rest[0] -in @('-Gpu', '-Exclusive', '-Priority', '-AllSlots')) {
            switch ($rest[0]) { '-Gpu' { $gpu = $true } '-Exclusive' { $exclusive = $true } '-Priority' { $priority = $true } '-AllSlots' { $allSlots = $true } }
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
    if ($exclusive -and -not $gpu) { Write-Error 'build_lock: -Exclusive goes with -Gpu (every build slot and the GPU lock)'; exit 2 }
    if ($rest.Count -gt 0 -and $rest[0] -eq '--') { $rest = @($rest | Select-Object -Skip 1) }
    if ($allSlots -and $gpu -and -not $exclusive) { Write-Error 'build_lock: -AllSlots is a build-lock option; with -Gpu use -Exclusive'; exit 2 }
    if ($exclusive) { $allSlots = $true }
    if ($rest.Count -eq 0) { Write-Error 'usage: build_lock.ps1 [-Status] | -Night on [-Hours N] [-Slots N] | -Night off | -Quiet on [-Hours N] | -Quiet off | [-Gpu [-Exclusive]] [-AllSlots] [-Priority] [-HoldMinutes N] [-GraceSeconds N] COMMAND [ARGS...]'; exit 2 }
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
        if ($exclusive) { foreach ($l in @(Enter-BuildLockExclusive -Purpose $purpose -HoldMinutes $hold -GraceSeconds $grace -Priority:$priority)) { $locks.Add($l) } }
        elseif (-not $gpu) { $locks.Add((Enter-BuildLock -Purpose $purpose -HoldMinutes $hold -GraceSeconds $grace -Priority:$priority -AllSlots:$allSlots)) }
        else { $locks.Add((Enter-BuildLock -Kind gpu -Purpose $purpose -HoldMinutes $hold -GraceSeconds $grace -Priority:$priority)) }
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
